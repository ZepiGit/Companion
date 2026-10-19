#include <windows.h>
#include <d3d11.h>
#include <wrl/client.h>
#include <iostream>
#include "imgui.h"
#include "imgui_impl_dx11.h"
using Microsoft::WRL::ComPtr;
namespace {
bool force_failure = true, force_index_failure = true;
HRESULT actual_failure = S_OK, index_failure = S_OK;
unsigned vertex_maps{}, index_maps{}, vertex_unmaps{}, index_unmaps{};
ComPtr<ID3D11Buffer> own_vertex_buffer;
}
HRESULT CompanionImGuiFontUploadResult();
// Nur dieses Testbinary setzt den Buildschalter. Kein Device-Reset: eine
// ungültige Texturbreite erzeugt einen echten normalen API-Fehler im OwnDevice.
HRESULT CompanionTestCreateFontTexture(ID3D11Device* device, const D3D11_TEXTURE2D_DESC* description,
    const D3D11_SUBRESOURCE_DATA* data, ID3D11Texture2D** texture) {
    auto desc = *description;
    if (force_failure) desc.Width = 0;
    const auto result = device->CreateTexture2D(&desc,data,texture);
    if (force_failure) actual_failure = result;
    return result;
}
// Ein Read-Map auf unseren Write-only-Indexbuffer liefert einen echten lokalen
// API-Fehler. Alle erfolgreichen Maps/Unmaps laufen unverändert über D3D11.
HRESULT CompanionTestMapBuffer(ID3D11DeviceContext* context, ID3D11Buffer* buffer, D3D11_MAPPED_SUBRESOURCE* mapped) {
    D3D11_BUFFER_DESC description{}; buffer->GetDesc(&description);
    const bool index = (description.BindFlags & D3D11_BIND_INDEX_BUFFER) != 0;
    if (!index) own_vertex_buffer = buffer;
    const auto result = context->Map(buffer,0,index && force_index_failure ? D3D11_MAP_READ : D3D11_MAP_WRITE_DISCARD,0,mapped);
    if (index && force_index_failure) index_failure = result;
    if (SUCCEEDED(result)) { if (index) ++index_maps; else ++vertex_maps; }
    return result;
}
void CompanionTestUnmapBuffer(ID3D11DeviceContext* context, ID3D11Buffer* buffer) {
    D3D11_BUFFER_DESC description{}; buffer->GetDesc(&description);
    context->Unmap(buffer,0);
    if (description.BindFlags & D3D11_BIND_INDEX_BUFFER) ++index_unmaps; else ++vertex_unmaps;
}
void render_own_frame() {
    auto& io = ImGui::GetIO(); io.DisplaySize = {64.f,64.f}; io.DeltaTime = 1.f / 60.f;
    ImGui::NewFrame(); ImGui::GetForegroundDrawList()->AddRectFilled({8.f,8.f},{48.f,48.f},IM_COL32_WHITE);
    ImGui::Render(); ImGui_ImplDX11_RenderDrawData(ImGui::GetDrawData());
}
int main() {
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    ComPtr<ID3D11Device> device; ComPtr<ID3D11DeviceContext> context;
    if (FAILED(D3D11CreateDevice(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,0,nullptr,0,D3D11_SDK_VERSION,&device,nullptr,&context))) return 1;
    ImGui::CreateContext(); ImGui::GetIO().IniFilename = nullptr; ImGui::GetIO().LogFilename = nullptr;
    ImGui::GetIO().Fonts->AddFontDefault();
    if (!ImGui_ImplDX11_Init(device.Get(),context.Get())) return 2;
    if (ImGui_ImplDX11_CreateDeviceObjects() || !FAILED(actual_failure) || CompanionImGuiFontUploadResult() != actual_failure
        || ImGui::GetIO().Fonts->TexID != 0) return 3;
    std::cout << "PASS actual CreateTexture2D failure propagated without assert/null release HRESULT=" << static_cast<long>(actual_failure) << '\n';
    force_failure = false;
    if (!ImGui_ImplDX11_CreateDeviceObjects() || FAILED(CompanionImGuiFontUploadResult()) || ImGui::GetIO().Fonts->TexID == 0) return 4;
    std::cout << "PASS GPU assets recover after the failed upload\n";
    render_own_frame();
    if (!FAILED(index_failure) || vertex_maps != 1 || index_maps != 0 || vertex_unmaps != 1 || index_unmaps != 0) {
        std::cerr << "FAIL vertex buffer cleanup after index Map failure: maps=" << vertex_maps << "/" << index_maps
            << " unmaps=" << vertex_unmaps << "/" << index_unmaps << '\n'; return 5;
    }
    D3D11_MAPPED_SUBRESOURCE probe{};
    if (!own_vertex_buffer || FAILED(context->Map(own_vertex_buffer.Get(),0,D3D11_MAP_WRITE_DISCARD,0,&probe))) return 7;
    context->Unmap(own_vertex_buffer.Get(),0);
    std::cout << "PASS actual index Map failure releases mapped vertex buffer HRESULT=" << static_cast<long>(index_failure) << '\n';
    force_index_failure = false; render_own_frame();
    if (vertex_maps != 2 || index_maps != 1 || vertex_unmaps != 2 || index_unmaps != 1) return 6;
    std::cout << "PASS next frame maps/uploads/unmaps both own buffers after failure\n";
    ImGui_ImplDX11_Shutdown(); ImGui::DestroyContext(); return 0;
}
