#include "identity.h"
#include "render_gate.h"
#include "resource_binding.h"
#include "graphics_state.h"
#include <thread>
#include <functional>
#include <iostream>
#include <stdexcept>
#include <d3dcompiler.h>
#include <d3d11shader.h>
using namespace companion::native_overlay;
namespace {
void require(bool value) { if (!value) throw std::runtime_error("assertion failed"); }
void succeeded(HRESULT result, const char* stage) { if (FAILED(result)) throw std::runtime_error(std::string(stage) + " HRESULT=" + std::to_string(static_cast<long>(result))); }
template<class Predicate> bool until(Predicate predicate) { const auto start = tick_ms(); while (!predicate() && tick_ms() - start < 1000) Sleep(0); return predicate(); }
}
int main() {
    unsigned passed{};
    const auto test = [&](const char* name, const std::function<void()>& action) {
        try { action(); ++passed; std::cout << "PASS " << name << '\n'; }
        catch (const std::exception& error) { std::cerr << "FAIL " << name << ": " << error.what() << '\n'; std::exit(1); }
    };
    test("recursive draw is skipped without blocking",[] {
        RenderGate gate; RenderGate::Draw first(gate); require(static_cast<bool>(first)); RenderGate::Draw nested(gate); require(!nested);
    });
    test("resize waits only for the current draw while other Presents skip",[] {
        RenderGate gate; std::atomic<bool> probe_done{}, probe_drew{}, resized{}; std::thread resize, probe;
        bool resize_marked{}, probe_fast{};
        {
            RenderGate::Draw current(gate);
            resize = std::thread([&] { RenderGate::Resize transition(gate); resized = true; });
            resize_marked = until([&] { return gate.resizes() == 1; });
            probe = std::thread([&] { RenderGate::Draw candidate(gate); probe_drew = static_cast<bool>(candidate); probe_done = true; });
            probe_fast = until([&] { return probe_done.load(); });
        }
        resize.join(); probe.join(); require(resize_marked && probe_fast && !probe_drew && resized && gate.resizes() == 0);
    });
    test("overlapping resize leases keep draws gated until both return",[] {
        RenderGate gate; std::atomic<unsigned> entered{}; std::atomic<bool> release{};
        const auto transition = [&] { RenderGate::Resize resize(gate); ++entered; while (!release) Sleep(0); };
        std::thread a(transition), b(transition); const auto both = until([&] { return entered == 2; });
        bool skipped{}; { RenderGate::Draw draw(gate); skipped = !draw; }
        release = true; a.join(); b.join(); RenderGate::Draw next(gate); require(both && skipped && next && gate.resizes() == 0);
    });
    test("resize does not hold the draw mutex during the original call",[] {
        RenderGate gate; std::atomic<bool> updated{}; std::thread worker; bool completed{};
        { RenderGate::Resize resize(gate); worker = std::thread([&] { RenderGate::Update update(gate); updated = true; }); completed = until([&] { return updated.load(); }); }
        worker.join(); require(completed);
    });
    test("reentrant resize is identified without a self deadlock",[] {
        RenderGate gate; RenderGate::Draw draw(gate); RenderGate::Resize resize(gate); require(resize.reentrant_draw());
    });
    test("auxiliary and late old-chain failures cannot reset a new GPU binding",[] {
        ResourceBinding state; const auto old = state.begin(11); const auto current = state.begin(22);
        require(!state.observe(33)); require(!state.invalidate(old)); require(state.valid(current)); require(!state.must_reset(current));
        require(state.invalidate(current)); require(!state.valid(current)); const auto fresh = state.begin(33);
        require(!state.must_reset(fresh)); require(!state.invalidate(current)); require(state.valid(fresh));
    });
    test("same-cookie ABA and old prepare completion keep the new ticket",[] {
        ResourceBinding state; const auto old = state.begin(7); require(state.invalidate(old)); const auto fresh = state.begin(7);
        require(!state.valid(old)); require(!state.invalidate(old)); require(state.valid(fresh)); require(!state.must_reset(fresh));
    });
    test("explicit target names and approved hashes are strict",[] {
        require(target_basename_allowed(L"C:\\Riot Games\\League of Legends\\Game\\League of Legends.exe",TargetKind::League));
        require(!target_basename_allowed(L"C:\\Temp\\League of Legends.exe",TargetKind::League));
        require(!target_basename_allowed(L"C:\\Riot Games\\League of Legends\\Game\\other.exe",TargetKind::League));
        require(parse_sha256(std::wstring(64,L'a')).has_value()); require(!parse_sha256(std::wstring(63,L'a'))); require(!parse_sha256(std::wstring(64,L'g')));
    });
    test("own executable identity includes file ID and SHA256",[] {
        const auto identity = image_identity(module_path()); require(identity.has_value());
        auto changed = *identity; changed.sha256[0] ^= 1; require(changed != *identity); require(process_creation_time(GetCurrentProcess()) != 0);
    });
    ComPtr<ID3D11Device> device; ComPtr<ID3D11DeviceContext> context;
    require(SUCCEEDED(D3D11CreateDevice(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,0,nullptr,0,D3D11_SDK_VERSION,&device,nullptr,&context)));
    D3D11_TEXTURE2D_DESC desc{}; desc.Width = desc.Height = 8; desc.MipLevels = desc.ArraySize = 1; desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.SampleDesc.Count = 1; desc.BindFlags = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
    ComPtr<ID3D11Texture2D> a,b,overlay; ComPtr<ID3D11RenderTargetView> ra,rb,ro;
    require(SUCCEEDED(device->CreateTexture2D(&desc,nullptr,&a)) && SUCCEEDED(device->CreateTexture2D(&desc,nullptr,&b)) && SUCCEEDED(device->CreateTexture2D(&desc,nullptr,&overlay)));
    require(SUCCEEDED(device->CreateRenderTargetView(a.Get(),nullptr,&ra)) && SUCCEEDED(device->CreateRenderTargetView(b.Get(),nullptr,&rb)) && SUCCEEDED(device->CreateRenderTargetView(overlay.Get(),nullptr,&ro)));
    ID3D11RenderTargetView* initial[2]{ra.Get(),rb.Get()};
    test("actual D3D state restores both MRTs and host predication",[&] {
        context->OMSetRenderTargets(2,initial,nullptr);
        D3D11_QUERY_DESC query{D3D11_QUERY_OCCLUSION_PREDICATE,0}; ComPtr<ID3D11Predicate> predicate;
        require(SUCCEEDED(device->CreatePredicate(&query,&predicate))); context->Begin(predicate.Get()); context->End(predicate.Get()); context->SetPredication(predicate.Get(),TRUE);
        {
            GraphicsState state(context.Get(),overlay.Get()); require(state.supported()); state.begin(ro.Get());
            ComPtr<ID3D11Predicate> active; BOOL value{}; context->GetPredication(&active,&value); require(!active);
        }
        ID3D11RenderTargetView* after[2]{}; context->OMGetRenderTargets(2,after,nullptr); const auto equal = after[0] == ra.Get() && after[1] == rb.Get(); for (auto* view : after) if (view) view->Release();
        ComPtr<ID3D11Predicate> active; BOOL value{}; context->GetPredication(&active,&value); require(equal && active.Get() == predicate.Get() && value == TRUE);
        context->SetPredication(nullptr,FALSE);
    });
    test("actual backbuffer SRV alias safely skips without mutating state",[&] {
        context->OMSetRenderTargets(2,initial,nullptr); ComPtr<ID3D11ShaderResourceView> srv; require(SUCCEEDED(device->CreateShaderResourceView(overlay.Get(),nullptr,&srv)));
        auto* view = srv.Get(); context->PSSetShaderResources(4,1,&view);
        { GraphicsState state(context.Get(),overlay.Get()); require(!state.supported()); }
        ComPtr<ID3D11ShaderResourceView> after; context->PSGetShaderResources(4,1,&after); require(after.Get() == srv.Get());
        view = nullptr; context->PSSetShaderResources(4,1,&view);
    });
    test("actual geometry class instances are restored with balanced references",[&] {
        const char source[] = R"(
            interface IStyle { float4 apply(float4 color); };
            class CopyStyle : IStyle { float4 apply(float4 color) { return color; } };
            IStyle selectedStyle;
            struct Vertex { float4 position : SV_POSITION; float4 color : COLOR; };
            [maxvertexcount(3)]
            void main(triangle Vertex input[3], inout TriangleStream<Vertex> stream) {
                for (uint i = 0; i < 3; ++i) { Vertex v = input[i]; v.color = selectedStyle.apply(v.color); stream.Append(v); }
            }
        )";
        ComPtr<ID3DBlob> shader_code, errors;
        const auto compiled = D3DCompile(source,sizeof(source),nullptr,nullptr,nullptr,"main","gs_5_0",D3DCOMPILE_SKIP_OPTIMIZATION,0,&shader_code,&errors);
        if (FAILED(compiled) && errors) std::cerr << static_cast<const char*>(errors->GetBufferPointer());
        succeeded(compiled,"compile linked GS");
        ComPtr<ID3D11ClassLinkage> linkage; ComPtr<ID3D11GeometryShader> shader; ComPtr<ID3D11ClassInstance> instance;
        succeeded(device->CreateClassLinkage(&linkage),"create linkage");
        succeeded(device->CreateGeometryShader(shader_code->GetBufferPointer(),shader_code->GetBufferSize(),linkage.Get(),&shader),"create linked GS");
        succeeded(linkage->CreateClassInstance("CopyStyle",0,0,0,0,&instance),"create GS class instance");
        ComPtr<ID3D11ShaderReflection> reflection;
        succeeded(D3DReflect(shader_code->GetBufferPointer(),shader_code->GetBufferSize(),IID_PPV_ARGS(&reflection)),"reflect GS interfaces");
        require(reflection->GetNumInterfaceSlots() == 1);
        auto* binding = instance.Get(); context->GSSetShader(shader.Get(),&binding,1);
        instance->AddRef(); const auto before = instance->Release();
        for (unsigned i = 0; i < 100; ++i) {
            GraphicsState state(context.Get(),overlay.Get()); require(state.supported()); state.begin(ro.Get());
            ID3D11GeometryShader* captured{}; ID3D11ClassInstance* classes[256]{}; UINT count = 256;
            context->GSGetShader(&captured,classes,&count);
            require(captured == nullptr && count == 0);
        }
        instance->AddRef(); const auto after = instance->Release();
        ID3D11GeometryShader* restored{}; ID3D11ClassInstance* classes[256]{}; UINT count = 256;
        context->GSGetShader(&restored,classes,&count);
        const bool same = restored == shader.Get() && count == 1 && classes[0] == instance.Get();
        if (restored) restored->Release(); for (UINT i = 0; i < count; ++i) if (classes[i]) classes[i]->Release();
        if (!same || before != after) std::cerr << "GS restored=" << same << " classcount=" << count << " refs=" << before << "->" << after << '\n';
        require(same && before == after); context->GSSetShader(nullptr,nullptr,0);
    });
    test("actual bound OM UAV gates the overlay and preserves its view",[&] {
        D3D11_BUFFER_DESC buffer{}; buffer.ByteWidth = 64; buffer.Usage = D3D11_USAGE_DEFAULT; buffer.BindFlags = D3D11_BIND_UNORDERED_ACCESS;
        buffer.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED; buffer.StructureByteStride = 4;
        ComPtr<ID3D11Buffer> resource; ComPtr<ID3D11UnorderedAccessView> uav; require(SUCCEEDED(device->CreateBuffer(&buffer,nullptr,&resource)) && SUCCEEDED(device->CreateUnorderedAccessView(resource.Get(),nullptr,&uav)));
        auto* unordered = uav.Get(); context->OMSetRenderTargetsAndUnorderedAccessViews(2,initial,nullptr,2,1,&unordered,nullptr);
        { GraphicsState state(context.Get(),overlay.Get()); require(!state.supported()); }
        ComPtr<ID3D11UnorderedAccessView> after; context->OMGetRenderTargetsAndUnorderedAccessViews(0,nullptr,nullptr,2,1,&after); require(after.Get() == uav.Get());
        unordered = nullptr; context->OMSetRenderTargetsAndUnorderedAccessViews(2,initial,nullptr,2,1,&unordered,nullptr);
    });
    std::cout << passed << " native graphics/identity/concurrency tests passed\n";
}
