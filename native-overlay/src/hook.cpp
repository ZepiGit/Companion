#include "receiver.h"
#include <d3d11.h>
#include <dxgi.h>
#include <wrl/client.h>
#include <atomic>
#include <array>
#include "MinHook.h"
#include "imgui.h"
#include "imgui_impl_dx11.h"

using Microsoft::WRL::ComPtr;
using namespace companion::native_overlay;
namespace {
using Present = HRESULT (STDMETHODCALLTYPE*)(IDXGISwapChain*,UINT,UINT);
using Resize = HRESULT (STDMETHODCALLTYPE*)(IDXGISwapChain*,UINT,UINT,UINT,DXGI_FORMAT,UINT);
Present original_present{};
Resize original_resize{};
std::atomic<std::uint64_t> frames{};
std::atomic<std::uint64_t> skipped{};
std::atomic<bool> started{};
Receiver receiver;
std::mutex render_mutex;
ComPtr<ID3D11Device> device;
ComPtr<ID3D11DeviceContext> context;
ComPtr<ID3D11RenderTargetView> target;
IDXGISwapChain* active_chain{};
ImGuiContext* imgui{};
ImFont* tier_font{};
HWND window{};
bool fixture{};
bool captured{};
HMODULE own_module{};
DWORD WINAPI receiver_thread(void*);

// Der erste PoC rendert nur ohne gebundene OM-UAVs und ohne Backbuffer-SRV.
// Sonst bleibt der fremde Pipelinezustand vollständig unangetastet.
struct OutputState {
    std::array<ComPtr<ID3D11RenderTargetView>,8> targets;
    ComPtr<ID3D11DepthStencilView> depth;
    UINT count{};
    bool supported{true};
    ID3D11DeviceContext* saved_context{};
    bool changed{};
    OutputState(ID3D11DeviceContext* ctx, ID3D11Texture2D* buffer) {
        saved_context = ctx;
        ID3D11RenderTargetView* views[8]{}; ID3D11DepthStencilView* depth_view{};
        ctx->OMGetRenderTargets(8,views,&depth_view); depth.Attach(depth_view);
        for (UINT i = 0; i < 8; ++i) { targets[i].Attach(views[i]); if (views[i]) count = i + 1; }
        if (count < 8) {
            ID3D11UnorderedAccessView* uavs[8]{};
            ctx->OMGetRenderTargetsAndUnorderedAccessViews(0,nullptr,nullptr,count,8 - count,uavs);
            for (UINT i = 0; i < 8 - count; ++i) if (uavs[i]) { supported = false; uavs[i]->Release(); }
        }
        ComPtr<ID3D11Resource> backbuffer; buffer->QueryInterface(IID_PPV_ARGS(&backbuffer));
        const auto check_resources = [&](auto get) {
            ID3D11ShaderResourceView* srvs[D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT]{};
            (ctx->*get)(0,D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT,srvs);
            for (auto* srv : srvs) if (srv) {
                ComPtr<ID3D11Resource> resource; srv->GetResource(&resource);
                if (resource.Get() == backbuffer.Get()) supported = false;
                srv->Release();
            }
        };
        check_resources(&ID3D11DeviceContext::VSGetShaderResources); check_resources(&ID3D11DeviceContext::PSGetShaderResources);
        check_resources(&ID3D11DeviceContext::GSGetShaderResources); check_resources(&ID3D11DeviceContext::HSGetShaderResources);
        check_resources(&ID3D11DeviceContext::DSGetShaderResources); check_resources(&ID3D11DeviceContext::CSGetShaderResources);
        ID3D11UnorderedAccessView* cs_uavs[8]{}; ctx->CSGetUnorderedAccessViews(0,8,cs_uavs);
        for (auto* uav : cs_uavs) if (uav) {
            ComPtr<ID3D11Resource> resource; uav->GetResource(&resource);
            if (resource.Get() == backbuffer.Get()) supported = false;
            uav->Release();
        }
    }
    void bind(ID3D11RenderTargetView* view) { changed = true; saved_context->OMSetRenderTargets(1,&view,nullptr); }
    void restore(ID3D11DeviceContext* ctx) {
        ID3D11RenderTargetView* views[8]{};
        for (UINT i = 0; i < 8; ++i) views[i] = targets[i].Get();
        ctx->OMSetRenderTargets(count,views,depth.Get());
        changed = false;
    }
    ~OutputState() { if (changed) restore(saved_context); }
};
// ImGui DX11 setzt diese drei Shaderstufen auf null und sichert sie selbst nicht.
struct OtherShaders {
    ID3D11HullShader* hull{}; ID3D11DomainShader* domain{}; ID3D11ComputeShader* compute{};
    ID3D11ClassInstance* hc[256]{}; ID3D11ClassInstance* dc[256]{}; ID3D11ClassInstance* cc[256]{};
    UINT hn{256}, dn{256}, cn{256};
    ID3D11DeviceContext* saved_context{};
    bool restored{};
    explicit OtherShaders(ID3D11DeviceContext* ctx) : saved_context(ctx) {
        ctx->HSGetShader(&hull,hc,&hn); ctx->DSGetShader(&domain,dc,&dn); ctx->CSGetShader(&compute,cc,&cn);
    }
    void restore(ID3D11DeviceContext* ctx) {
        if (restored) return;
        ctx->HSSetShader(hull,hc,hn); ctx->DSSetShader(domain,dc,dn); ctx->CSSetShader(compute,cc,cn);
        if (hull) hull->Release(); if (domain) domain->Release(); if (compute) compute->Release();
        for (UINT i = 0; i < hn; ++i) if (hc[i]) hc[i]->Release();
        for (UINT i = 0; i < dn; ++i) if (dc[i]) dc[i]->Release();
        for (UINT i = 0; i < cn; ++i) if (cc[i]) cc[i]->Release();
        restored = true;
    }
    ~OtherShaders() { restore(saved_context); }
};

bool create_target(IDXGISwapChain* chain) {
    ComPtr<ID3D11Texture2D> buffer;
    return SUCCEEDED(chain->GetBuffer(0,IID_PPV_ARGS(&buffer))) && SUCCEEDED(device->CreateRenderTargetView(buffer.Get(),nullptr,&target));
}
bool initialize_renderer(IDXGISwapChain* chain) {
    if (active_chain) return active_chain == chain;
    DXGI_SWAP_CHAIN_DESC description{};
    if (FAILED(chain->GetDesc(&description)) || !description.OutputWindow) return false;
    DWORD pid{}; GetWindowThreadProcessId(description.OutputWindow,&pid);
    if (pid != GetCurrentProcessId() || FAILED(chain->GetDevice(IID_PPV_ARGS(&device))) || device->GetFeatureLevel() != D3D_FEATURE_LEVEL_11_0) return false;
    device->GetImmediateContext(&context);
    if (!create_target(chain)) return false;
    imgui = ImGui::CreateContext();
    ImGui::SetCurrentContext(imgui);
    auto& io = ImGui::GetIO(); io.IniFilename = nullptr; io.LogFilename = nullptr;
    io.ConfigFlags |= ImGuiConfigFlags_NoMouse | ImGuiConfigFlags_NoKeyboard;
    wchar_t windows_directory[MAX_PATH]{};
    if (GetWindowsDirectoryW(windows_directory,MAX_PATH)) {
        const auto font = std::filesystem::path(windows_directory) / L"Fonts" / L"segoeui.ttf";
        if (std::filesystem::is_regular_file(font)) {
            io.Fonts->AddFontFromFileTTF(font.string().c_str(),13.f);
            tier_font = io.Fonts->AddFontFromFileTTF(font.string().c_str(),24.f);
        }
    }
    if (io.Fonts->Fonts.empty()) io.Fonts->AddFontDefault();
    if (!ImGui_ImplDX11_Init(device.Get(),context.Get())) { ImGui::DestroyContext(imgui); imgui = nullptr; return false; }
    active_chain = chain; window = description.OutputWindow;
    diagnostic("DX11 renderer initialized in own harness");
    return true;
}
ImU32 tier_color(const std::string& tier) {
    if (tier == "S") return IM_COL32(243,184,89,255);
    if (tier == "A") return IM_COL32(165,139,250,255);
    if (tier == "B") return IM_COL32(80,183,242,255);
    if (tier == "C") return IM_COL32(98,195,153,255);
    return IM_COL32(169,180,194,255);
}
void badge(ImDrawList* draw, const Badge& value) {
    const auto x = static_cast<float>(value.rect.x), y = static_cast<float>(value.rect.y);
    const auto width = static_cast<float>(value.rect.width), height = static_cast<float>(value.rect.height);
    draw->AddRectFilled({x,y},{x + width,y + height},IM_COL32(12,20,32,238),8.f);
    draw->AddRect({x,y},{x + width,y + height},IM_COL32(83,104,128,230),8.f,0,1.f);
    draw->AddText(tier_font,24.f,{x + 10.f,y + 4.f},tier_color(value.tier),value.tier.c_str());
    draw->AddText(nullptr,13.f,{x + 42.f,y + 11.f},IM_COL32(222,230,239,255),value.scope.c_str());
}
void capture(IDXGISwapChain* chain, const Frame& frame) {
    ComPtr<ID3D11Texture2D> buffer, staging;
    if (FAILED(chain->GetBuffer(0,IID_PPV_ARGS(&buffer)))) return;
    D3D11_TEXTURE2D_DESC desc{}; buffer->GetDesc(&desc);
    if (desc.SampleDesc.Count != 1 || (desc.Format != DXGI_FORMAT_R8G8B8A8_UNORM && desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM)) return;
    desc.Usage = D3D11_USAGE_STAGING; desc.BindFlags = 0; desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ; desc.MiscFlags = 0;
    if (FAILED(device->CreateTexture2D(&desc,nullptr,&staging))) return;
    context->CopyResource(staging.Get(),buffer.Get());
    D3D11_MAPPED_SUBRESOURCE mapped{};
    if (FAILED(context->Map(staging.Get(),0,D3D11_MAP_READ,0,&mapped))) return;
    BITMAPFILEHEADER header{}; header.bfType = 0x4d42; header.bfOffBits = sizeof(header) + sizeof(BITMAPINFOHEADER); header.bfSize = header.bfOffBits + desc.Width * desc.Height * 4;
    BITMAPINFOHEADER info{}; info.biSize = sizeof(info); info.biWidth = static_cast<LONG>(desc.Width); info.biHeight = -static_cast<LONG>(desc.Height); info.biPlanes = 1; info.biBitCount = 32; info.biCompression = BI_RGB;
    const auto directory = module_path().parent_path();
    std::ofstream file(directory / "hook-frame.bmp",std::ios::binary);
    file.write(reinterpret_cast<const char*>(&header),sizeof(header)); file.write(reinterpret_cast<const char*>(&info),sizeof(info));
    std::vector<unsigned char> row(desc.Width * 4);
    for (UINT y = 0; y < desc.Height; ++y) {
        const auto* input = static_cast<const unsigned char*>(mapped.pData) + static_cast<std::size_t>(y) * mapped.RowPitch;
        std::copy(input,input + row.size(),row.begin());
        if (desc.Format == DXGI_FORMAT_R8G8B8A8_UNORM) for (UINT x = 0; x < desc.Width; ++x) std::swap(row[x * 4],row[x * 4 + 2]);
        file.write(reinterpret_cast<const char*>(row.data()),static_cast<std::streamsize>(row.size()));
    }
    context->Unmap(staging.Get(),0);
    BOOL fullscreen{}; const auto hr = chain->GetFullscreenState(&fullscreen,nullptr);
    std::ofstream metadata(directory / "hook-frame.json");
    metadata << Json{{"testHarness",true},{"pid",GetCurrentProcessId()},{"capturedAtUnixMs",wall_ms()},
        {"presentHookFrames",frames.load()},{"width",desc.Width},{"height",desc.Height},
        {"getFullscreenStateHresult",static_cast<long>(hr)},{"swapchainFullscreen",fullscreen != FALSE},{"fixture",fixture},
        {"badgeCount",frame.badges.size()},{"markerCount",frame.markers.size()}}.dump(2);
    captured = true; diagnostic("own swapchain frame captured after Present hook rendering");
}
HRESULT STDMETHODCALLTYPE present_hook(IDXGISwapChain* chain, UINT sync, UINT flags) {
    try {
    if (!(flags & DXGI_PRESENT_TEST)) {
        const std::lock_guard guard(render_mutex);
        if (initialize_renderer(chain) && (target || create_target(chain))) {
            ComPtr<ID3D11Texture2D> buffer;
            if (SUCCEEDED(chain->GetBuffer(0,IID_PPV_ARGS(&buffer)))) {
                OutputState output(context.Get(),buffer.Get());
                if (!output.supported) {
                    if (skipped.fetch_add(1) == 0) diagnostic("renderer skipped unsupported OM-UAV/backbuffer alias state");
                    // original Present erst nach Freigabe des Renderlocks aufrufen.
                } else {
                D3D11_TEXTURE2D_DESC desc{}; buffer->GetDesc(&desc);
                ImGui::SetCurrentContext(imgui);
                auto& io = ImGui::GetIO(); io.DisplaySize = {static_cast<float>(desc.Width),static_cast<float>(desc.Height)}; io.DeltaTime = 1.f / 60.f;
                ImGui_ImplDX11_NewFrame(); ImGui::NewFrame();
                auto* draw = ImGui::GetForegroundDrawList();
                POINT origin{}; ClientToScreen(window,&origin); RECT client{}; GetClientRect(window,&client);
                const auto state = receiver.frame(desc.Width,desc.Height,origin.x,origin.y,client.right,client.bottom);
                for (const auto& value : state.badges) badge(draw,value);
                for (const auto& marker : state.markers) {
                    const ImVec2 p{static_cast<float>(marker.x),static_cast<float>(marker.y)};
                    const auto size = ImGui::CalcTextSize(marker.text.c_str());
                    draw->AddRectFilled({p.x - size.x / 2.f - 5.f,p.y - 3.f},{p.x + size.x / 2.f + 5.f,p.y + size.y + 3.f},IM_COL32(9,18,29,240),4.f);
                    draw->AddText({p.x - size.x / 2.f,p.y},IM_COL32(237,207,143,255),marker.text.c_str());
                }
                // Dieser Build akzeptiert ausschließlich unseren Harness. Keine Demo im Spiel.
                draw->AddText(tier_font,22.f,{24.f,24.f},IM_COL32(232,201,111,255),"TEST HARNESS | DX11 PRESENT HOOK");
                draw->AddText({24.f,55.f},IM_COL32(208,221,236,255),state.enabled ? "IPC: frischer Snapshot" : "IPC: keine frischen Daten");
                ImGui::Render();
                OtherShaders other_shaders(context.Get());
                output.bind(target.Get());
                ImGui_ImplDX11_RenderDrawData(ImGui::GetDrawData());
                output.restore(context.Get()); other_shaders.restore(context.Get());
                ++frames;
                receiver.rendered();
                if (frames.load() == 1) {
                    diagnostic("first hooked Present rendered");
                    const auto thread = CreateThread(nullptr,0,receiver_thread,nullptr,0,nullptr);
                    if (thread) CloseHandle(thread);
                }
                BOOL fullscreen{}; chain->GetFullscreenState(&fullscreen,nullptr);
                if (!captured && frames.load() >= 90 && (!fixture || !state.badges.empty())
                    && (!has_argument(L"--fullscreen") || fullscreen)) capture(chain,state);
                }
            }
        }
    }
    } catch (...) { diagnostic("renderer exception: frame skipped"); }
    return original_present(chain,sync,flags);
}
HRESULT STDMETHODCALLTYPE resize_hook(IDXGISwapChain* chain, UINT count, UINT width, UINT height, DXGI_FORMAT format, UINT flags) {
    const std::lock_guard guard(render_mutex);
    if (chain == active_chain) target.Reset();
    return original_resize(chain,count,width,height,format,flags);
}
LRESULT CALLBACK dummy_proc(HWND hwnd, UINT message, WPARAM w, LPARAM l) { return DefWindowProcW(hwnd,message,w,l); }
DWORD WINAPI receiver_thread(void*) { receiver.run(fixture); return 0; }
}
extern "C" __declspec(dllexport) std::uint64_t WINAPI OverlayFrameCount() { return frames.load(); }
extern "C" __declspec(dllexport) std::uint64_t WINAPI OverlaySkippedFrameCount() { return skipped.load(); }
extern "C" __declspec(dllexport) DWORD WINAPI StartOverlay(void*) {
    if (started.exchange(true)) return ERROR_ALREADY_INITIALIZED;
    const auto executable = module_path();
    // Der PoC kann absichtlich in keinen fremden Prozess geladen werden.
    if (executable != module_path(own_module).parent_path() / L"CompanionOverlayHarness.exe") return ERROR_ACCESS_DENIED;
    fixture = has_argument(L"--fixture");
    const auto instance = GetModuleHandleW(nullptr);
    WNDCLASSEXW klass{sizeof(klass)}; klass.lpfnWndProc = dummy_proc; klass.hInstance = instance; klass.lpszClassName = L"CompanionOverlayProbe";
    if (!RegisterClassExW(&klass) && GetLastError() != ERROR_CLASS_ALREADY_EXISTS) return GetLastError();
    const auto hwnd = CreateWindowExW(0,klass.lpszClassName,L"",WS_OVERLAPPEDWINDOW,0,0,64,64,nullptr,nullptr,instance,nullptr);
    if (!hwnd) return GetLastError();
    DXGI_SWAP_CHAIN_DESC desc{}; desc.BufferCount = 2; desc.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT; desc.OutputWindow = hwnd; desc.SampleDesc.Count = 1; desc.Windowed = TRUE; desc.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
    ComPtr<IDXGISwapChain> chain; ComPtr<ID3D11Device> probe_device; ComPtr<ID3D11DeviceContext> probe_context;
    const auto hr = D3D11CreateDeviceAndSwapChain(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,0,nullptr,0,D3D11_SDK_VERSION,&desc,&chain,&probe_device,nullptr,&probe_context);
    DWORD result = ERROR_SUCCESS;
    if (FAILED(hr)) result = static_cast<DWORD>(hr);
    else {
        auto** table = *reinterpret_cast<void***>(chain.Get());
        const auto init = MH_Initialize();
        if (init != MH_OK || MH_CreateHook(table[8],reinterpret_cast<void*>(present_hook),reinterpret_cast<void**>(&original_present)) != MH_OK
            || MH_CreateHook(table[13],reinterpret_cast<void*>(resize_hook),reinterpret_cast<void**>(&original_resize)) != MH_OK
            || MH_EnableHook(MH_ALL_HOOKS) != MH_OK) result = ERROR_FUNCTION_FAILED;
    }
    chain.Reset(); probe_context.Reset(); probe_device.Reset(); DestroyWindow(hwnd); UnregisterClassW(klass.lpszClassName,instance);
    if (result != ERROR_SUCCESS) { diagnostic("hook setup failed code=" + std::to_string(result)); return result; }
    diagnostic("Present+ResizeBuffers hooks installed; harness-only scope");
    return ERROR_SUCCESS;
}
BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) own_module = instance;
    return TRUE;
}
