#include "identity.h"
#include "native_receiver.h"
#include "render_gate.h"
#include "resource_binding.h"
#include "graphics_state.h"
#include "MinHook.h"
#include "imgui.h"
#include "imgui_impl_dx11.h"
#include <dxgi.h>
#include <process.h>
#include <optional>

using namespace companion::native_overlay;
HRESULT CompanionImGuiFontUploadResult();
namespace {
using Present = HRESULT (STDMETHODCALLTYPE*)(IDXGISwapChain*,UINT,UINT);
using Resize = HRESULT (STDMETHODCALLTYPE*)(IDXGISwapChain*,UINT,UINT,UINT,DXGI_FORMAT,UINT);
Present original_present{};
Resize original_resize{};
HMODULE own_module{};
const GUID chain_cookie_guid{0xa866ef04,0x06cf,0x4342,{0xb5,0x74,0x76,0x0e,0x0e,0x82,0x32,0x19}};
thread_local unsigned present_depth{};

struct Request {
    std::uint64_t serial{}, cookie{};
    HWND window{};
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
};
struct Prepared {
    Request binding;
    ImGuiContext* imgui{};
    ImFont* tier_font{};
    ~Prepared() {
        if (imgui) { ImGui::SetCurrentContext(imgui); if (ImGui::GetIO().BackendRendererUserData) ImGui_ImplDX11_Shutdown(); ImGui::DestroyContext(imgui); }
    }
};
struct Core {
    explicit Core(const Bootstrap& value) : config(value), stop(CreateEventW(nullptr,TRUE,FALSE,nullptr)),
        work(CreateEventW(nullptr,FALSE,FALSE,nullptr)), fonts_ready(CreateEventW(nullptr,TRUE,FALSE,nullptr)), receiver(stop) {}
    Bootstrap config;
    using HarnessCapture = void (WINAPI*)(IDXGISwapChain*,UINT,UINT,std::uint64_t);
    HarnessCapture harness_capture{};
    HANDLE stop{}, work{}, fonts_ready{}, worker{}, reader{};
    RenderGate gate;
    NativeReceiver receiver;
    std::mutex request_mutex;
    std::optional<Request> pending;
    std::unique_ptr<Prepared> ready;
    std::vector<unsigned char> font_bytes;
    ResourceBinding resources;
    std::atomic<std::uint64_t> callbacks{}, drawn{}, capable{}, skipped{}, resize_count{}, last_badges{}, last_markers{};
    std::atomic<DWORD> issue{};
    std::atomic<bool> stopping{}, disabled{};
    std::atomic<bool> stop_complete{};
    std::atomic<DWORD> stop_result{};
    std::atomic<std::uint64_t> last_request_tick{};
};
std::atomic<Core*> core{};
std::mutex bootstrap_mutex;
void log_worker(const std::string& line) {
    std::ofstream file(module_path(own_module).parent_path() / "native-product.log",std::ios::app);
    file << wall_ms() << " pid=" << GetCurrentProcessId() << " " << line << '\n';
}
struct Callback {
    Core* value;
    explicit Callback(Core* current) : value(current) { if (value) ++value->callbacks; }
    ~Callback() { if (value) --value->callbacks; }
};
void load_fonts(Core& value) {
    wchar_t directory[MAX_PATH]{};
    if (!GetWindowsDirectoryW(directory,MAX_PATH)) return;
    std::ifstream file(std::filesystem::path(directory) / L"Fonts" / L"segoeui.ttf",std::ios::binary | std::ios::ate);
    if (!file) return;
    const auto size = file.tellg();
    if (size <= 0 || size > 16 * 1024 * 1024) return;
    value.font_bytes.resize(static_cast<std::size_t>(size)); file.seekg(0);
    if (!file.read(reinterpret_cast<char*>(value.font_bytes.data()),size)) value.font_bytes.clear();
}
std::unique_ptr<Prepared> prepare(Core& value, const Request& request) {
    if (FAILED(request.device->GetDeviceRemovedReason())) return {};
    auto result = std::make_unique<Prepared>(); result->binding = request;
    result->imgui = ImGui::CreateContext(); ImGui::SetCurrentContext(result->imgui);
    auto& io = ImGui::GetIO(); io.IniFilename = nullptr; io.LogFilename = nullptr;
    io.ConfigFlags |= ImGuiConfigFlags_NoMouse | ImGuiConfigFlags_NoKeyboard;
    if (!value.font_bytes.empty()) {
        ImFontConfig font_config; font_config.FontDataOwnedByAtlas = false;
        io.Fonts->AddFontFromMemoryTTF(value.font_bytes.data(),static_cast<int>(value.font_bytes.size()),13.f,&font_config);
        result->tier_font = io.Fonts->AddFontFromMemoryTTF(value.font_bytes.data(),static_cast<int>(value.font_bytes.size()),24.f,&font_config);
    } else io.Fonts->AddFontDefault();
    // Shader and font upload runs in the worker, never in the Present hook.
    if (!ImGui_ImplDX11_Init(request.device.Get(),request.context.Get())) return {};
    if (!ImGui_ImplDX11_CreateDeviceObjects()) {
        const auto font_error = CompanionImGuiFontUploadResult();
        value.issue = FAILED(font_error) ? static_cast<DWORD>(font_error) : ERROR_NOT_READY;
        return {};
    }
    return result;
}
unsigned __stdcall receiver_worker(void* parameter) {
    auto& value = *static_cast<Core*>(parameter);
    try { value.receiver.run(value.config.fixture != 0); } catch (...) { value.issue = ERROR_INVALID_DATA; }
    return 0;
}
unsigned __stdcall prepare_worker(void* parameter) {
    auto& value = *static_cast<Core*>(parameter);
    try {
        load_fonts(value); SetEvent(value.fonts_ready);
        std::uint64_t last_log{};
        std::uint64_t handled_invalidation{};
        const HANDLE waits[2]{value.stop,value.work};
        while (WaitForMultipleObjects(2,waits,FALSE,250) != WAIT_OBJECT_0) {
            std::optional<Request> request;
            { const std::lock_guard lock(value.request_mutex); request = std::move(value.pending); value.pending.reset(); }
            const auto invalidated = value.resources.invalidated();
            if (request || invalidated != handled_invalidation) {
                RenderGate::Update update(value.gate);
                handled_invalidation = invalidated;
                const auto request_current = request && value.resources.valid({request->serial,request->cookie});
                if (value.ready && (request_current || value.resources.must_reset({value.ready->binding.serial,value.ready->binding.cookie}))) value.ready.reset();
                if (request_current && !value.stopping) {
                    auto candidate = prepare(value,*request);
                    if (candidate && !value.stopping && value.resources.valid({request->serial,request->cookie}) && SUCCEEDED(request->device->GetDeviceRemovedReason())) { value.ready = std::move(candidate); value.issue = 0; log_worker("GPU resources ready; fullscreen-only renderer"); }
                    else if (candidate || !value.issue.load()) value.issue = ERROR_NOT_READY;
                }
            }
            if (tick_ms() - last_log >= 2000) {
                last_log = tick_ms();
                log_worker("diagnostic frames=" + std::to_string(value.drawn.load()) + " capable=" + std::to_string(value.capable.load())
                    + " skipped=" + std::to_string(value.skipped.load()) + " badges=" + std::to_string(value.last_badges.load())
                    + " markers=" + std::to_string(value.last_markers.load()) + " pipePackets=" + std::to_string(value.receiver.accepted_packets.load())
                    + " issue=" + std::to_string(value.issue.load()));
            }
        }
        { RenderGate::Update update(value.gate); value.ready.reset(); }
        log_worker("renderer worker stopped");
    } catch (...) { value.issue = ERROR_FUNCTION_FAILED; SetEvent(value.fonts_ready); }
    return 0;
}
std::uint64_t cookie(IDXGISwapChain* chain) {
    std::uint64_t result{}; UINT size = sizeof(result);
    if (SUCCEEDED(chain->GetPrivateData(chain_cookie_guid,&size,&result)) && size == sizeof(result) && result) return result;
    static std::atomic<std::uint64_t> next{}; result = ++next;
    return SUCCEEDED(chain->SetPrivateData(chain_cookie_guid,sizeof(result),&result)) ? result : 0;
}
void request_device(Core& value, IDXGISwapChain* chain, std::uint64_t identity, HWND window) {
    if (value.resources.cookie() == identity && tick_ms() - value.last_request_tick.load() < 1000) return;
    ComPtr<ID3D11Device> device;
    if (FAILED(chain->GetDevice(IID_PPV_ARGS(&device))) || device->GetFeatureLevel() != D3D_FEATURE_LEVEL_11_0
        || (device->GetCreationFlags() & D3D11_CREATE_DEVICE_SINGLETHREADED) || FAILED(device->GetDeviceRemovedReason())) {
        value.issue = ERROR_NOT_SUPPORTED; return;
    }
    const std::unique_lock lock(value.request_mutex,std::try_to_lock);
    if (!lock.owns_lock()) return;
    const auto ticket = value.resources.begin(identity);
    Request request; request.serial = ticket.serial; request.cookie = ticket.cookie; request.window = window;
    request.device = std::move(device); request.device->GetImmediateContext(&request.context);
    value.pending = std::move(request); value.last_request_tick = tick_ms(); SetEvent(value.work);
}
ImU32 color(const std::string& tier) {
    if (tier == "S") return IM_COL32(243,184,89,255); if (tier == "A") return IM_COL32(165,139,250,255);
    if (tier == "B") return IM_COL32(80,183,242,255); if (tier == "C") return IM_COL32(98,195,153,255);
    return IM_COL32(169,180,194,255);
}
void draw_frame(Prepared& renderer, const Frame& frame, UINT width, UINT height, bool harness) {
    ImGui::SetCurrentContext(renderer.imgui); auto& io = ImGui::GetIO();
    io.DisplaySize = {static_cast<float>(width),static_cast<float>(height)}; io.DeltaTime = 1.f / 60.f;
    // The pinned DX11 NewFrame helper would recreate shaders and fonts if the
    // sampler is missing. This initialization belongs only in the worker.
    ImGui::NewFrame(); auto* draw = ImGui::GetForegroundDrawList();
    if (harness) draw->AddText(renderer.tier_font,22.f,{24.f,24.f},IM_COL32(232,201,111,255),"TEST HARNESS | NATIVE FULLSCREEN ADAPTER");
    for (const auto& badge : frame.badges) {
        const auto x = static_cast<float>(badge.rect.x), y = static_cast<float>(badge.rect.y), w = static_cast<float>(badge.rect.width);
        draw->AddRectFilled({x,y},{x + w,y + 36.f},IM_COL32(12,20,32,238),8.f);
        draw->AddRect({x,y},{x + w,y + 36.f},IM_COL32(83,104,128,230),8.f);
        draw->AddText(renderer.tier_font,24.f,{x + 10.f,y + 4.f},color(badge.tier),badge.tier.c_str());
        draw->AddText({x + 42.f,y + 11.f},IM_COL32(222,230,239,255),badge.scope.c_str());
    }
    for (const auto& marker : frame.markers) {
        const auto x = static_cast<float>(marker.x), y = static_cast<float>(marker.y); const auto size = ImGui::CalcTextSize(marker.text.c_str());
        draw->AddRectFilled({x - size.x / 2.f - 5.f,y - 3.f},{x + size.x / 2.f + 5.f,y + size.y + 3.f},IM_COL32(9,18,29,240),4.f);
        draw->AddText({x - size.x / 2.f,y},IM_COL32(237,207,143,255),marker.text.c_str());
    }
    ImGui::Render(); ImGui_ImplDX11_RenderDrawData(ImGui::GetDrawData());
}
bool physical_client(HWND window, POINT& origin, RECT& client) {
    // Switch only our own read coordinates, then restore the host DPI context before
    // DirectX. Do not change the window size or the game configuration.
    const auto previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    const bool okay = ClientToScreen(window,&origin) && GetClientRect(window,&client);
    if (previous) SetThreadDpiAwarenessContext(previous);
    return okay;
}
HRESULT STDMETHODCALLTYPE native_present(IDXGISwapChain* chain, UINT sync, UINT flags) {
    auto* value = core.load(); Callback callback(value);
    const bool outer = present_depth++ == 0;
    bool capable = false;
    if (value && outer && !value->stopping && !value->disabled && !(flags & DXGI_PRESENT_TEST)) try {
        BOOL fullscreen{}; DXGI_SWAP_CHAIN_DESC desc{};
        if (SUCCEEDED(chain->GetFullscreenState(&fullscreen,nullptr)) && fullscreen && SUCCEEDED(chain->GetDesc(&desc))
            && reinterpret_cast<std::uint64_t>(desc.OutputWindow) == value->config.window && GetForegroundWindow() == desc.OutputWindow && !IsIconic(desc.OutputWindow)) {
            RenderGate::Draw draw(value->gate);
            if (draw) {
                const auto identity = cookie(chain);
                if (identity && (!value->ready || value->ready->binding.cookie != identity)) {
                    if (value->resources.cookie() != identity || (!value->ready && value->issue.load() != 0)) request_device(*value,chain,identity,desc.OutputWindow);
                } else if (identity && value->ready && value->resources.valid({value->ready->binding.serial,identity}) && SUCCEEDED(value->ready->binding.device->GetDeviceRemovedReason())) {
                    auto& renderer = *value->ready;
                    ComPtr<ID3D11Texture2D> buffer;
                    if (SUCCEEDED(chain->GetBuffer(0,IID_PPV_ARGS(&buffer)))) {
                        D3D11_TEXTURE2D_DESC texture{}; buffer->GetDesc(&texture);
                        if (texture.SampleDesc.Count == 1 && (texture.Format == DXGI_FORMAT_R8G8B8A8_UNORM || texture.Format == DXGI_FORMAT_B8G8R8A8_UNORM)) {
                            ComPtr<ID3D11RenderTargetView> target;
                            if (SUCCEEDED(renderer.binding.device->CreateRenderTargetView(buffer.Get(),nullptr,&target))) {
                                GraphicsState state(renderer.binding.context.Get(),buffer.Get());
                                if (state.supported()) {
                                    capable = true; ++value->capable;
                                    POINT origin{}; RECT client{};
                                    if (physical_client(desc.OutputWindow,origin,client)) {
                                        const auto frame = value->receiver.frame(texture.Width,texture.Height,origin.x,origin.y,client.right,client.bottom);
                                        value->last_badges = frame.badges.size(); value->last_markers = frame.markers.size();
                                        if (frame.enabled && (!frame.badges.empty() || !frame.markers.empty())) {
                                            state.begin(target.Get()); draw_frame(renderer,frame,texture.Width,texture.Height,value->config.kind == TargetKind::Harness); ++value->drawn;
                                            if (value->config.kind == TargetKind::Harness && value->harness_capture)
                                                value->harness_capture(chain,static_cast<UINT>(frame.badges.size()),static_cast<UINT>(frame.markers.size()),value->drawn.load());
                                        }
                                    }
                                } else ++value->skipped;
                            }
                        } else value->issue = ERROR_NOT_SUPPORTED;
                    }
                }
            } else ++value->skipped;
        }
    } catch (...) { value->issue = ERROR_FUNCTION_FAILED; }
    // All extra backbuffer, RTV, and state references are released here.
    ResourceTicket presented_binding;
    if (value && outer && !value->stopping) {
        DXGI_SWAP_CHAIN_DESC observed{}; std::uint64_t identity{}; UINT size = sizeof(identity);
        if (SUCCEEDED(chain->GetDesc(&observed)) && reinterpret_cast<std::uint64_t>(observed.OutputWindow) == value->config.window
            && SUCCEEDED(chain->GetPrivateData(chain_cookie_guid,&size,&identity)) && size == sizeof(identity)) {
            const std::unique_lock lock(value->request_mutex,std::try_to_lock);
            if (lock.owns_lock()) presented_binding = value->resources.observe(identity);
        }
    }
    const auto result = original_present(chain,sync,flags);
    --present_depth;
    if (value && !value->stopping) {
        if (capable && SUCCEEDED(result) && result != DXGI_STATUS_OCCLUDED) value->receiver.presented();
        if (result == DXGI_ERROR_DEVICE_REMOVED || result == DXGI_ERROR_DEVICE_RESET || result == DXGI_ERROR_DEVICE_HUNG || result == DXGI_ERROR_DRIVER_INTERNAL_ERROR) {
            const std::unique_lock lock(value->request_mutex,std::try_to_lock);
            if (lock.owns_lock() && value->resources.invalidate(presented_binding)) {
                value->issue = static_cast<DWORD>(result); value->last_request_tick = 0; SetEvent(value->work);
            }
        }
    }
    return result;
}
HRESULT STDMETHODCALLTYPE native_resize(IDXGISwapChain* chain, UINT count, UINT width, UINT height, DXGI_FORMAT format, UINT flags) {
    auto* value = core.load(); Callback callback(value);
    if (!value || value->stopping) return original_resize(chain,count,width,height,format,flags);
    RenderGate::Resize resize(value->gate); ++value->resize_count;
    if (resize.reentrant_draw()) { value->disabled = true; value->issue = ERROR_INVALID_STATE; }
    // No lock of ours wraps the host call, so its HRESULT passes through unchanged.
    return original_resize(chain,count,width,height,format,flags);
}
LRESULT CALLBACK probe_proc(HWND window, UINT message, WPARAM w, LPARAM l) { return DefWindowProcW(window,message,w,l); }
DWORD install_hooks() {
    const auto instance = GetModuleHandleW(nullptr); WNDCLASSEXW klass{sizeof(klass)};
    klass.lpfnWndProc = probe_proc; klass.hInstance = instance; klass.lpszClassName = L"CompanionNativeDX11Probe";
    if (!RegisterClassExW(&klass) && GetLastError() != ERROR_CLASS_ALREADY_EXISTS) return GetLastError();
    const auto window = CreateWindowExW(0,klass.lpszClassName,L"",WS_OVERLAPPEDWINDOW,0,0,64,64,nullptr,nullptr,instance,nullptr);
    if (!window) return GetLastError();
    DXGI_SWAP_CHAIN_DESC desc{}; desc.BufferCount = 2; desc.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT; desc.OutputWindow = window; desc.SampleDesc.Count = 1; desc.Windowed = TRUE; desc.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
    ComPtr<IDXGISwapChain> chain; ComPtr<ID3D11Device> device; ComPtr<ID3D11DeviceContext> context;
    const auto result = D3D11CreateDeviceAndSwapChain(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,0,nullptr,0,D3D11_SDK_VERSION,&desc,&chain,&device,nullptr,&context);
    DWORD error = ERROR_SUCCESS;
    if (FAILED(result)) error = static_cast<DWORD>(result);
    else { auto** table = *reinterpret_cast<void***>(chain.Get());
        if (MH_Initialize() != MH_OK || MH_CreateHook(table[8],reinterpret_cast<void*>(native_present),reinterpret_cast<void**>(&original_present)) != MH_OK
            || MH_CreateHook(table[13],reinterpret_cast<void*>(native_resize),reinterpret_cast<void**>(&original_resize)) != MH_OK || MH_EnableHook(MH_ALL_HOOKS) != MH_OK) error = ERROR_FUNCTION_FAILED;
    }
    chain.Reset(); context.Reset(); device.Reset(); DestroyWindow(window); UnregisterClassW(klass.lpszClassName,instance); return error;
}
}
extern "C" __declspec(dllexport) DWORD WINAPI StartNativeOverlay(void* parameter) {
    const std::lock_guard bootstrap_lock(bootstrap_mutex);
    if (core.load()) return ERROR_ALREADY_INITIALIZED;
    if (!parameter) return ERROR_INVALID_PARAMETER;
    const auto config = *static_cast<const Bootstrap*>(parameter);
    if (config.magic != bootstrap_magic || config.version != 1 || config.size != sizeof(Bootstrap) || config.process_id != GetCurrentProcessId()
        || config.created_at != process_creation_time(GetCurrentProcess()) || !config.window || !target_basename_allowed(module_path(),config.kind)
        || (config.kind == TargetKind::League && config.fixture)) return ERROR_ACCESS_DENIED;
    const auto image = image_identity(module_path());
    DWORD owner{}; GetWindowThreadProcessId(reinterpret_cast<HWND>(config.window),&owner);
    if (!image || *image != config.image || owner != GetCurrentProcessId()) return ERROR_ACCESS_DENIED;
    if (config.kind == TargetKind::Harness && module_path().parent_path() != module_path(own_module).parent_path()) return ERROR_ACCESS_DENIED;
    auto* value = new Core(config); core.store(value);
    if (config.kind == TargetKind::Harness) value->harness_capture = reinterpret_cast<Core::HarnessCapture>(GetProcAddress(GetModuleHandleW(nullptr),"CaptureNativeHarnessFrame"));
    if (!value->stop || !value->work || !value->fonts_ready) return ERROR_NOT_ENOUGH_MEMORY;
    value->worker = reinterpret_cast<HANDLE>(_beginthreadex(nullptr,0,prepare_worker,value,0,nullptr));
    value->reader = reinterpret_cast<HANDLE>(_beginthreadex(nullptr,0,receiver_worker,value,0,nullptr));
    if (!value->worker || !value->reader || WaitForSingleObject(value->fonts_ready,5000) != WAIT_OBJECT_0) {
        value->stopping = true; SetEvent(value->stop); SetEvent(value->work); return ERROR_NOT_READY;
    }
    const auto result = install_hooks(); log_worker("native bootstrap result=" + std::to_string(result) + " fullscreen-only; no automatic frontend routing");
    if (result != ERROR_SUCCESS) { value->stopping = true; MH_DisableHook(MH_ALL_HOOKS); SetEvent(value->stop); SetEvent(value->work); }
    return result;
}
extern "C" __declspec(dllexport) DWORD WINAPI StopNativeOverlay(void*) {
    const std::lock_guard bootstrap_lock(bootstrap_mutex);
    auto* value = core.load(); if (!value) return ERROR_NOT_READY;
    if (value->stop_complete) return value->stop_result.load();
    value->stopping = true;
    if (value->stop) SetEvent(value->stop); if (value->work) SetEvent(value->work);
    const auto disabled = MH_DisableHook(MH_ALL_HOOKS);
    const auto began = tick_ms();
    while (value->callbacks.load() && tick_ms() - began < 5000) Sleep(1);
    if (value->callbacks.load()) return ERROR_TIMEOUT;
    HANDLE workers[2]{}; DWORD count{};
    if (value->worker) workers[count++] = value->worker; if (value->reader) workers[count++] = value->reader;
    if (count && WaitForMultipleObjects(count,workers,TRUE,5000) != WAIT_OBJECT_0) return ERROR_TIMEOUT;
    value->stop_result = disabled == MH_OK || disabled == MH_ERROR_NOT_INITIALIZED ? ERROR_SUCCESS : ERROR_FUNCTION_FAILED;
    value->stop_complete = true;
    for (auto handle : {value->worker,value->reader,value->fonts_ready,value->work,value->stop}) if (handle) CloseHandle(handle);
    // The DLL, core, and trampoline stay resident on purpose. No hot-unload.
    return value->stop_result.load();
}
extern "C" __declspec(dllexport) std::uint64_t WINAPI OverlayFrameCount() { const auto* value = core.load(); return value ? value->drawn.load() : 0; }
extern "C" __declspec(dllexport) std::uint64_t WINAPI OverlaySkippedFrameCount() { const auto* value = core.load(); return value ? value->skipped.load() : 0; }
BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID) { if (reason == DLL_PROCESS_ATTACH) own_module = instance; return TRUE; }
