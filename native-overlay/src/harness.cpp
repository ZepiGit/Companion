#include "model.h"
#include "platform.h"
#include "harness_display.h"
#include <d3d11.h>
#include <dxgi.h>
#include <wrl/client.h>
#include <thread>
#include <atomic>

using Microsoft::WRL::ComPtr;
using namespace companion::native_overlay;
namespace {
ComPtr<IDXGISwapChain> chain;
ComPtr<ID3D11Device> device;
ComPtr<ID3D11DeviceContext> context;
ComPtr<ID3D11RenderTargetView> target;
ComPtr<ID3D11RenderTargetView> second_target;
ComPtr<ID3D11UnorderedAccessView> test_uav;
bool mrt{}, uav{};
std::atomic<std::uint64_t> fixture_connections{};
std::atomic<std::uint64_t> harness_device_generation{1};
bool resize_pending{};
UINT requested_width{}, requested_height{};
Json desktop_mode_json(const std::optional<DesktopMode>& mode) {
    if (!mode) return nullptr;
    const auto length = static_cast<int>(mode->device_name.size());
    const auto bytes = WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,mode->device_name.data(),length,nullptr,0,nullptr,nullptr);
    std::string name(bytes > 0 ? static_cast<std::size_t>(bytes) : 0,'\0');
    if (bytes > 0) WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,mode->device_name.data(),length,name.data(),bytes,nullptr,nullptr);
    return {{"deviceName",name},
        {"width",mode->mode.dmPelsWidth},{"height",mode->mode.dmPelsHeight},{"refreshHz",mode->mode.dmDisplayFrequency},
        {"orientation",mode->mode.dmDisplayOrientation},{"bitsPerPixel",mode->mode.dmBitsPerPel}};
}
struct HarnessShutdown {
    HWND window{};
    std::optional<DesktopMode> original;
    DesktopRestoreResult result;
    bool completed{};
    void finish() {
        if (completed) return;
        completed = true;
        if (chain) chain->SetFullscreenState(FALSE,nullptr);
        if (context) context->ClearState();
        target.Reset(); second_target.Reset(); test_uav.Reset(); chain.Reset(); context.Reset(); device.Reset();
        if (IsWindow(window)) DestroyWindow(window);
        result = restore_desktop_mode(original);
    }
    ~HarnessShutdown() { finish(); }
};
LRESULT CALLBACK window_proc(HWND hwnd, UINT message, WPARAM w, LPARAM l) {
    if (message == WM_CLOSE) { DestroyWindow(hwnd); return 0; }
    if (message == WM_DESTROY) { PostQuitMessage(0); return 0; }
    if (message == WM_KEYDOWN && w == VK_ESCAPE) { DestroyWindow(hwnd); return 0; }
    if (message == WM_KEYDOWN && w == VK_F11 && chain) {
        BOOL full{}; chain->GetFullscreenState(&full,nullptr); chain->SetFullscreenState(!full,nullptr); return 0;
    }
    if (message == WM_SIZE && w != SIZE_MINIMIZED) {
        requested_width = LOWORD(l); requested_height = HIWORD(l); resize_pending = true;
    }
    return DefWindowProcW(hwnd,message,w,l);
}
bool create_target() {
    ComPtr<ID3D11Texture2D> buffer;
    if (FAILED(chain->GetBuffer(0,IID_PPV_ARGS(&buffer))) || FAILED(device->CreateRenderTargetView(buffer.Get(),nullptr,&target))) return false;
    if (mrt) {
        D3D11_TEXTURE2D_DESC desc{}; buffer->GetDesc(&desc); desc.BindFlags = D3D11_BIND_RENDER_TARGET;
        ComPtr<ID3D11Texture2D> texture;
        if (FAILED(device->CreateTexture2D(&desc,nullptr,&texture)) || FAILED(device->CreateRenderTargetView(texture.Get(),nullptr,&second_target))) return false;
    }
    return true;
}
DWORD WINAPI fixture_server(void* parameter) {
    const auto hwnd = static_cast<HWND>(parameter);
    std::ifstream file(module_path().parent_path() / "valid-snapshot.json");
    Json packet; try { file >> packet; } catch (...) { diagnostic("TEST fixture missing or invalid"); return 1; }
    const auto sid = current_user_sid(), name = pipe_name(true);
    if (sid.empty() || name.empty()) return 2;
    PSECURITY_DESCRIPTOR descriptor{};
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorW((L"D:P(A;;GRGW;;;" + sid + L")").c_str(),SDDL_REVISION_1,&descriptor,nullptr)) return 3;
    SECURITY_ATTRIBUTES security{sizeof(security),descriptor,FALSE};
    const auto pipe = CreateNamedPipeW(name.c_str(),PIPE_ACCESS_OUTBOUND | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,1,65536,0,1000,&security);
    LocalFree(descriptor);
    if (pipe == INVALID_HANDLE_VALUE) { diagnostic("TEST fixture pipe creation failed"); return 4; }
    const auto event = CreateEventW(nullptr,TRUE,FALSE,nullptr);
    if (!event) { CloseHandle(pipe); return 5; }
    std::uint64_t sequence = 0;
    bool forced_disconnect{};
    while (IsWindow(hwnd)) {
    ResetEvent(event);
    OVERLAPPED operation{}; operation.hEvent = event;
    if (!ConnectNamedPipe(pipe,&operation)) {
        const auto error = GetLastError();
        if (error == ERROR_IO_PENDING) {
            DWORD transferred{};
            if (WaitForSingleObject(event,15000) != WAIT_OBJECT_0 || !GetOverlappedResult(pipe,&operation,&transferred,FALSE)) {
                CancelIoEx(pipe,&operation); GetOverlappedResult(pipe,&operation,&transferred,TRUE); Sleep(100); continue;
            }
        } else if (error != ERROR_PIPE_CONNECTED) { Sleep(100); continue; }
    }
    ++fixture_connections;
    diagnostic("TEST fixture pipe connected (own process only)");
    while (IsWindow(hwnd)) {
        const auto now = wall_ms();
        RECT rect{}; GetClientRect(hwnd,&rect); POINT origin{}; ClientToScreen(hwnd,&origin);
        const auto width = rect.right - rect.left, height = rect.bottom - rect.top;
        packet["backendEpoch"] = "own-harness-test-" + std::to_string(GetCurrentProcessId());
        packet["sequence"] = ++sequence; packet["sentAtUnixMs"] = now;
        auto& selection = packet["augmentSelection"];
        selection["observationSequence"] = sequence; selection["revision"] = sequence;
        selection["freshnessAgeMs"] = 0; selection["visibilityAgeMs"] = 0; selection["identityAgeMs"] = 0;
        auto& geometry = selection["geometry"];
        geometry["captureWidthPx"] = width; geometry["captureHeightPx"] = height;
        geometry["gameClientRectPx"] = {{"x",origin.x},{"y",origin.y},{"width",width},{"height",height}};
        for (std::size_t i = 0; i < selection["choices"].size(); ++i) {
            auto& choice = selection["choices"][i];
            choice["cardRectPx"] = {{"x",static_cast<int>(width * (.18 + i * .23))},{"y",height / 3},{"width",static_cast<int>(width * .18)},{"height",height / 3}};
            auto& rating = choice["rating"];
            rating["sourceGeneratedAtUnixSeconds"] = now / 1000 - 60;
            rating["retrievedAtUnixSeconds"] = now / 1000; rating["evaluatedAtUnixSeconds"] = now / 1000;
        }
        packet["minimapFrame"] = {{"ttlMs",1200},{"evidenceBinding",{{"gameId",42},{"sessionKey","own-harness-test"},
            {"observedAtUnixMs",now},{"gameClientRectPx",geometry["gameClientRectPx"]}}},
            {"markers",Json::array({{{"xPx",origin.x + width - 150},{"yPx",origin.y + height - 100},{"text","TEST 1:23"},
                {"remainingSeconds",83},{"source","manual"},{"kind","jungle"}}})}};
        const auto line = packet.dump() + "\n";
        if (line.size() > max_packet_bytes) break;
        ResetEvent(event); operation = {}; operation.hEvent = event; DWORD written{};
        if (!WriteFile(pipe,line.data(),static_cast<DWORD>(line.size()),&written,&operation)) {
            if (GetLastError() != ERROR_IO_PENDING) break;
            if (WaitForSingleObject(event,1000) != WAIT_OBJECT_0 || !GetOverlappedResult(pipe,&operation,&written,FALSE)) {
                CancelIoEx(pipe,&operation); GetOverlappedResult(pipe,&operation,&written,TRUE); break;
            }
        }
        if (!forced_disconnect && has_argument(L"--fixture-reconnect") && sequence >= 8) {
            forced_disconnect = true; diagnostic("TEST forced fixture reconnect"); break;
        }
        Sleep(250);
    }
    DisconnectNamedPipe(pipe);
    diagnostic("TEST fixture client disconnected; waiting for reconnect");
    Sleep(100);
    }
    CloseHandle(event); CloseHandle(pipe); return 0;
}
}
// Nur die eigene Test-EXE stellt diesen Callback bereit. Die Produkt-DLL ruft
// ihn ausschließlich nach verifizierter Harness-Identität auf; nie in League.
extern "C" __declspec(dllexport) void WINAPI CaptureNativeHarnessFrame(IDXGISwapChain* swapchain, UINT badges, UINT markers, std::uint64_t frames) {
    static std::uint64_t captured_generation{};
    const auto generation = harness_device_generation.load();
    BOOL fullscreen{};
    if (captured_generation == generation || badges != 3 || markers != 1 || FAILED(swapchain->GetFullscreenState(&fullscreen,nullptr)) || !fullscreen) return;
    ComPtr<ID3D11Device> gpu; ComPtr<ID3D11DeviceContext> immediate; ComPtr<ID3D11Texture2D> buffer, staging;
    if (FAILED(swapchain->GetDevice(IID_PPV_ARGS(&gpu))) || FAILED(swapchain->GetBuffer(0,IID_PPV_ARGS(&buffer)))) return;
    gpu->GetImmediateContext(&immediate); D3D11_TEXTURE2D_DESC desc{}; buffer->GetDesc(&desc);
    if (desc.SampleDesc.Count != 1 || (desc.Format != DXGI_FORMAT_R8G8B8A8_UNORM && desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM)) return;
    desc.Usage = D3D11_USAGE_STAGING; desc.BindFlags = 0; desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ; desc.MiscFlags = 0;
    if (FAILED(gpu->CreateTexture2D(&desc,nullptr,&staging))) return;
    immediate->CopyResource(staging.Get(),buffer.Get()); D3D11_MAPPED_SUBRESOURCE mapped{};
    if (FAILED(immediate->Map(staging.Get(),0,D3D11_MAP_READ,0,&mapped))) return;
    BITMAPFILEHEADER header{}; header.bfType = 0x4d42; header.bfOffBits = sizeof(header) + sizeof(BITMAPINFOHEADER); header.bfSize = header.bfOffBits + desc.Width * desc.Height * 4;
    BITMAPINFOHEADER info{}; info.biSize = sizeof(info); info.biWidth = static_cast<LONG>(desc.Width); info.biHeight = -static_cast<LONG>(desc.Height); info.biPlanes = 1; info.biBitCount = 32; info.biCompression = BI_RGB;
    std::ofstream output(module_path().parent_path() / "native-frame.bmp",std::ios::binary);
    output.write(reinterpret_cast<const char*>(&header),sizeof(header)); output.write(reinterpret_cast<const char*>(&info),sizeof(info));
    std::vector<unsigned char> row(desc.Width * 4);
    for (UINT y = 0; y < desc.Height; ++y) {
        const auto* input = static_cast<const unsigned char*>(mapped.pData) + static_cast<std::size_t>(y) * mapped.RowPitch;
        std::copy(input,input + row.size(),row.begin());
        if (desc.Format == DXGI_FORMAT_R8G8B8A8_UNORM) for (UINT x = 0; x < desc.Width; ++x) std::swap(row[x * 4],row[x * 4 + 2]);
        output.write(reinterpret_cast<const char*>(row.data()),static_cast<std::streamsize>(row.size()));
    }
    immediate->Unmap(staging.Get(),0);
    std::ofstream metadata(module_path().parent_path() / "native-frame.json");
    metadata << Json{{"testHarness",true},{"nativeAdapter",true},{"pid",GetCurrentProcessId()},{"capturedAtUnixMs",wall_ms()},
        {"swapchainFullscreen",true},{"getFullscreenStateHresult",0},{"badgeCount",badges},{"markerCount",markers},
        {"nativeDrawFrames",frames},{"deviceGeneration",generation},{"width",desc.Width},{"height",desc.Height}}.dump(2);
    output.close(); metadata.close();
    const auto prefix = "native-frame-generation-" + std::to_string(generation);
    std::filesystem::copy_file(module_path().parent_path() / "native-frame.bmp",module_path().parent_path() / (prefix + ".bmp"),std::filesystem::copy_options::overwrite_existing);
    std::filesystem::copy_file(module_path().parent_path() / "native-frame.json",module_path().parent_path() / (prefix + ".json"),std::filesystem::copy_options::overwrite_existing);
    captured_generation = generation;
}
int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR, int) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    const auto desktop_before = read_primary_desktop_mode();
    WNDCLASSEXW klass{sizeof(klass)}; klass.lpfnWndProc = window_proc; klass.hInstance = instance; klass.lpszClassName = L"CompanionOwnDX11Harness";
    klass.hCursor = LoadCursorW(nullptr,IDC_ARROW);
    if (!RegisterClassExW(&klass)) return 1;
    const auto hidden = has_argument(L"--hidden");
    const auto fullscreen_requested = has_argument(L"--fullscreen") && !hidden;
    mrt = has_argument(L"--mrt"); uav = has_argument(L"--uav");
    const auto hwnd = CreateWindowExW(0,klass.lpszClassName,L"Companion TEST Harness — DX11 (Escape beendet, F11 Vollbild)",WS_OVERLAPPEDWINDOW,
        100,100,1280,720,nullptr,nullptr,instance,nullptr);
    if (!hwnd) return 2;
    HarnessShutdown shutdown{hwnd,desktop_before,{},false};
    DXGI_SWAP_CHAIN_DESC desc{}; desc.BufferCount = 2; desc.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT; desc.OutputWindow = hwnd; desc.SampleDesc.Count = 1;
    desc.Windowed = TRUE; desc.SwapEffect = DXGI_SWAP_EFFECT_DISCARD; desc.Flags = DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH;
    if (fullscreen_requested) {
        if (!desktop_before) return 10;
        const auto& mode = desktop_before->mode;
        desc.BufferDesc.Width = mode.dmPelsWidth; desc.BufferDesc.Height = mode.dmPelsHeight;
        desc.BufferDesc.RefreshRate.Numerator = mode.dmDisplayFrequency; desc.BufferDesc.RefreshRate.Denominator = 1;
        diagnostic("own fullscreen uses current monitor mode=" + std::to_string(mode.dmPelsWidth) + "x" + std::to_string(mode.dmPelsHeight)
            + " refresh=" + std::to_string(mode.dmDisplayFrequency));
    }
    if (FAILED(D3D11CreateDeviceAndSwapChain(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,0,nullptr,0,D3D11_SDK_VERSION,&desc,&chain,&device,nullptr,&context)) || !create_target()) return 3;
    if (uav) {
        D3D11_BUFFER_DESC buffer_desc{}; buffer_desc.ByteWidth = 64; buffer_desc.Usage = D3D11_USAGE_DEFAULT;
        buffer_desc.BindFlags = D3D11_BIND_UNORDERED_ACCESS; buffer_desc.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED; buffer_desc.StructureByteStride = 4;
        ComPtr<ID3D11Buffer> buffer;
        D3D11_UNORDERED_ACCESS_VIEW_DESC view{}; view.Format = DXGI_FORMAT_UNKNOWN; view.ViewDimension = D3D11_UAV_DIMENSION_BUFFER; view.Buffer.NumElements = 16; view.Buffer.Flags = D3D11_BUFFER_UAV_FLAG_COUNTER;
        if (FAILED(device->CreateBuffer(&buffer_desc,nullptr,&buffer)) || FAILED(device->CreateUnorderedAccessView(buffer.Get(),&view,&test_uav))) return 7;
    }
    resize_pending = false;
    if (!hidden) { ShowWindow(hwnd,SW_SHOW); UpdateWindow(hwnd); if (fullscreen_requested) SetForegroundWindow(hwnd); }
    // DXGI darf ohne sichtbares/fokussiertes Fenster ablehnen. Erst nach einem
    // Present und eigener Vordergrundbestätigung versuchen; keine Fokushacks.
    std::uint64_t fullscreen_attempts{}, last_fullscreen_attempt{};
    HRESULT fullscreen_result = DXGI_ERROR_NOT_CURRENTLY_AVAILABLE;
    bool ever_fullscreen{};
    std::ofstream(module_path().parent_path() / "hook-frame.json") << Json{{"testHarness",true},{"pid",GetCurrentProcessId()},
        {"pendingCapture",true},{"fullscreenRequested",fullscreen_requested}}.dump(2);
    if (has_argument(L"--fixture")) { const auto thread = CreateThread(nullptr,0,fixture_server,hwnd,0,nullptr); if (thread) CloseHandle(thread); }
    diagnostic("harness ready (TEST only)");
    const auto duration = has_argument(L"--long") ? 60000ULL : 12000ULL;
    const auto started_at = tick_ms();
    bool state_preserved = true; std::uint64_t state_checks{};
    bool recreated{}; std::uint64_t first_fullscreen_at{};
    bool native_stopped{}; DWORD native_stop_result = ERROR_NOT_READY, native_second_stop_result = ERROR_NOT_READY;
    int runtime_error{};
    MSG message{};
    while (message.message != WM_QUIT && tick_ms() - started_at < duration) {
        while (PeekMessageW(&message,nullptr,0,0,PM_REMOVE)) { TranslateMessage(&message); DispatchMessageW(&message); }
        if (message.message == WM_QUIT) break;
        if (resize_pending && requested_width && requested_height) {
            context->OMSetRenderTargets(0,nullptr,nullptr); target.Reset(); second_target.Reset();
            const auto hr = chain->ResizeBuffers(0,requested_width,requested_height,DXGI_FORMAT_UNKNOWN,DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH);
            if (FAILED(hr) || !create_target()) break;
            resize_pending = false;
        }
        const float color[4]{.035f,.065f,.105f,1.f};
        ID3D11RenderTargetView* views[2]{target.Get(),second_target.Get()};
        context->OMSetRenderTargets(mrt ? 2 : 1,views,nullptr); context->ClearRenderTargetView(target.Get(),color);
        if (uav) { auto* unordered = test_uav.Get(); const UINT initial = 7; context->OMSetRenderTargetsAndUnorderedAccessViews(mrt ? 2 : 1,views,nullptr,mrt ? 2 : 1,1,&unordered,&initial); }
        const auto hr = chain->Present(hidden ? 0 : 1,0);
        if (FAILED(hr)) { diagnostic("harness Present failed HRESULT=" + std::to_string(static_cast<long>(hr))); break; }
        BOOL current_fullscreen{}; chain->GetFullscreenState(&current_fullscreen,nullptr);
        ever_fullscreen = ever_fullscreen || current_fullscreen != FALSE;
        if (current_fullscreen && !first_fullscreen_at) first_fullscreen_at = tick_ms();
        ID3D11RenderTargetView* after[2]{}; context->OMGetRenderTargets(2,after,nullptr);
        state_preserved = state_preserved && after[0] == target.Get() && after[1] == second_target.Get();
        for (auto* view : after) if (view) view->Release();
        if (uav) {
            ID3D11UnorderedAccessView* after_uav{}; context->OMGetRenderTargetsAndUnorderedAccessViews(0,nullptr,nullptr,mrt ? 2 : 1,1,&after_uav);
            state_preserved = state_preserved && after_uav == test_uav.Get(); if (after_uav) after_uav->Release();
            D3D11_BUFFER_DESC counter_desc{}; counter_desc.ByteWidth = 4; counter_desc.Usage = D3D11_USAGE_STAGING; counter_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
            ComPtr<ID3D11Buffer> counter;
            if (SUCCEEDED(device->CreateBuffer(&counter_desc,nullptr,&counter))) {
                context->CopyStructureCount(counter.Get(),0,test_uav.Get()); D3D11_MAPPED_SUBRESOURCE mapped{};
                if (SUCCEEDED(context->Map(counter.Get(),0,D3D11_MAP_READ,0,&mapped))) { state_preserved = state_preserved && *static_cast<const UINT*>(mapped.pData) == 7; context->Unmap(counter.Get(),0); }
                else state_preserved = false;
            } else state_preserved = false;
        }
        ++state_checks;
        if (!recreated && has_argument(L"--recreate") && first_fullscreen_at && tick_ms() - first_fullscreen_at >= 4000) {
            if (uav) { runtime_error = 12; break; }
            chain->SetFullscreenState(FALSE,nullptr);
            context->OMSetRenderTargets(0,nullptr,nullptr); target.Reset(); second_target.Reset();
            chain.Reset(); context.Reset(); device.Reset();
            if (FAILED(D3D11CreateDeviceAndSwapChain(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,0,nullptr,0,D3D11_SDK_VERSION,&desc,&chain,&device,nullptr,&context)) || !create_target()) { runtime_error = 13; break; }
            ++harness_device_generation; recreated = true; resize_pending = false;
            current_fullscreen = FALSE;
            diagnostic("TEST actual device+swapchain recreated at same HWND");
        }
        if (!native_stopped && has_argument(L"--native-stop") && tick_ms() - started_at >= 2000) {
            using Stop = DWORD (WINAPI*)(void*);
            const auto native = GetModuleHandleW(L"CompanionNativeOverlay.dll");
            const auto stop = native ? reinterpret_cast<Stop>(GetProcAddress(native,"StopNativeOverlay")) : nullptr;
            native_stop_result = stop ? stop(nullptr) : ERROR_PROC_NOT_FOUND;
            native_second_stop_result = stop ? stop(nullptr) : ERROR_PROC_NOT_FOUND;
            native_stopped = true;
        }
        if (fullscreen_requested && !current_fullscreen && GetForegroundWindow() == hwnd
            && tick_ms() - last_fullscreen_attempt >= 250) {
            last_fullscreen_attempt = tick_ms(); ++fullscreen_attempts;
            ComPtr<IDXGIOutput> output;
            const auto output_result = chain->GetContainingOutput(&output);
            fullscreen_result = SUCCEEDED(output_result) ? chain->SetFullscreenState(TRUE,output.Get()) : output_result;
            chain->GetFullscreenState(&current_fullscreen,nullptr);
            ever_fullscreen = ever_fullscreen || current_fullscreen != FALSE;
            diagnostic("harness fullscreen attempt=" + std::to_string(fullscreen_attempts) + " HRESULT=" + std::to_string(static_cast<long>(fullscreen_result))
                + " ownForeground=true actual=" + (current_fullscreen ? "true" : "false"));
        }
        if (hidden) Sleep(16);
    }
    BOOL fullscreen{}; if (chain) chain->GetFullscreenState(&fullscreen,nullptr);
    diagnostic(std::string("harness stopping fullscreen=") + (fullscreen ? "true" : "false"));
    auto overlay = GetModuleHandleW(L"CompanionNativeOverlay.dll");
    const auto native_adapter = overlay != nullptr;
    if (!overlay) overlay = GetModuleHandleW(L"CompanionOverlay.dll");
    using Count = std::uint64_t (WINAPI*)();
    const auto rendered = overlay ? reinterpret_cast<Count>(GetProcAddress(overlay,"OverlayFrameCount")) : nullptr;
    const auto skipped_count = overlay ? reinterpret_cast<Count>(GetProcAddress(overlay,"OverlaySkippedFrameCount")) : nullptr;
    Json evidence{{"testHarness",true},{"nativeAdapter",native_adapter},{"pid",GetCurrentProcessId()},{"mrt",mrt},{"uav",uav},{"stateChecks",state_checks},
        {"statePreserved",state_preserved},{"hookRenderedFrames",rendered ? rendered() : 0},{"hookSkippedFrames",skipped_count ? skipped_count() : 0},
        {"fixtureConnections",fixture_connections.load()},
        {"deviceRecreated",recreated},{"deviceGeneration",harness_device_generation.load()},
        {"nativeStopTest",native_stopped},{"nativeStopResult",native_stop_result},{"nativeSecondStopResult",native_second_stop_result},
        {"swapchainFullscreen",fullscreen != FALSE},{"fullscreenRequested",fullscreen_requested},{"everFullscreen",ever_fullscreen},
        {"fullscreenAttempts",fullscreen_attempts},{"lastFullscreenHresult",static_cast<long>(fullscreen_result)},
        {"ownForegroundAtExit",GetForegroundWindow() == hwnd},{"completedAtUnixMs",wall_ms()}};
    shutdown.finish();
    evidence["desktopBefore"] = desktop_mode_json(desktop_before);
    evidence["desktopAfter"] = desktop_mode_json(shutdown.result.after);
    evidence["desktopRestoreAttempted"] = shutdown.result.attempted;
    // ChangeDisplaySettingsEx liefert DISP_CHANGE_*, keinen COM-HRESULT.
    evidence["desktopRestoreHRESULT"] = shutdown.result.api_result ? Json(*shutdown.result.api_result) : Json(nullptr);
    evidence["desktopModeRestored"] = shutdown.result.restored;
    std::ofstream(module_path().parent_path() / "harness-state.json") << evidence.dump(2);
    // Der injizierte PoC bleibt bis Prozessende geladen; kein unsicheres Hot-Unload.
    return runtime_error ? runtime_error : !state_preserved ? 8 : fullscreen_requested && !ever_fullscreen ? 9
        : native_stopped && (native_stop_result || native_second_stop_result) ? 11 : desktop_before && !shutdown.result.restored ? 14 : 0;
}
