param([Parameter(Mandatory)][string]$Upstream,[Parameter(Mandatory)][string]$Output)
$ErrorActionPreference = 'Stop'
# Narrow, project-owned MIT backend patch for Dear ImGui 1.91.9b. The vetted
# upstream archive stays unchanged; only build/ receives the derived copy.
$source = (Get-Content -LiteralPath $Upstream -Raw).Replace("`r`n","`n")
$beginMarker = 'static void ImGui_ImplDX11_CreateFontsTexture()'
$endMarker = 'static void ImGui_ImplDX11_DestroyFontsTexture()'
$begin = $source.IndexOf($beginMarker,[StringComparison]::Ordinal)
$end = $source.IndexOf($endMarker,[StringComparison]::Ordinal)
if ($begin -lt 0 -or $end -le $begin) { throw 'Pinned ImGui font function differs; refusing build patch' }
$replacement = @'
// Companion safety patch: Dear ImGui 1.91.9b, MIT (licenses/DearImGui.txt).
// GPU failure is reported to the worker instead of asserting/dereferencing null.
static HRESULT Companion_LastFontUploadResult = S_OK;
HRESULT CompanionImGuiFontUploadResult() { return Companion_LastFontUploadResult; }
#if defined(COMPANION_DX11_FONT_FAILURE_TEST)
extern HRESULT CompanionTestCreateFontTexture(ID3D11Device*, const D3D11_TEXTURE2D_DESC*, const D3D11_SUBRESOURCE_DATA*, ID3D11Texture2D**);
#endif
static bool ImGui_ImplDX11_CreateFontsTexture()
{
    ImGuiIO& io = ImGui::GetIO();
    ImGui_ImplDX11_Data* bd = ImGui_ImplDX11_GetBackendData();
    unsigned char* pixels = nullptr;
    int width = 0, height = 0;
    io.Fonts->GetTexDataAsRGBA32(&pixels, &width, &height);
    Companion_LastFontUploadResult = E_INVALIDARG;
    if (!pixels || width <= 0 || height <= 0 || width > 16384 || height > 16384)
        return false;
    D3D11_TEXTURE2D_DESC desc = {};
    desc.Width = static_cast<UINT>(width); desc.Height = static_cast<UINT>(height);
    desc.MipLevels = 1; desc.ArraySize = 1; desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.SampleDesc.Count = 1; desc.Usage = D3D11_USAGE_DEFAULT; desc.BindFlags = D3D11_BIND_SHADER_RESOURCE;
    D3D11_SUBRESOURCE_DATA data = {}; data.pSysMem = pixels; data.SysMemPitch = desc.Width * 4;
    ID3D11Texture2D* texture = nullptr;
#if defined(COMPANION_DX11_FONT_FAILURE_TEST)
    HRESULT result = CompanionTestCreateFontTexture(bd->pd3dDevice, &desc, &data, &texture);
#else
    HRESULT result = bd->pd3dDevice->CreateTexture2D(&desc, &data, &texture);
#endif
    Companion_LastFontUploadResult = FAILED(result) ? result : texture ? S_OK : E_FAIL;
    if (FAILED(Companion_LastFontUploadResult))
    {
        if (texture) texture->Release();
        return false;
    }
    D3D11_SHADER_RESOURCE_VIEW_DESC view = {};
    view.Format = DXGI_FORMAT_R8G8B8A8_UNORM; view.ViewDimension = D3D11_SRV_DIMENSION_TEXTURE2D; view.Texture2D.MipLevels = 1;
    result = bd->pd3dDevice->CreateShaderResourceView(texture, &view, &bd->pFontTextureView);
    texture->Release();
    Companion_LastFontUploadResult = FAILED(result) ? result : bd->pFontTextureView ? S_OK : E_FAIL;
    if (FAILED(Companion_LastFontUploadResult))
    {
        if (bd->pFontTextureView) bd->pFontTextureView->Release();
        bd->pFontTextureView = nullptr;
        return false;
    }
    io.Fonts->SetTexID((ImTextureID)bd->pFontTextureView);
    return true;
}

'@
$source = $source.Substring(0,$begin) + $replacement.Replace("`r`n","`n") + $source.Substring($end)
$original = "    ImGui_ImplDX11_CreateFontsTexture();`n`n    return true;"
$guard = @'
    if (!ImGui_ImplDX11_CreateFontsTexture() || !bd->pVertexShader || !bd->pPixelShader || !bd->pInputLayout
        || !bd->pVertexConstantBuffer || !bd->pBlendState || !bd->pRasterizerState || !bd->pDepthStencilState
        || !bd->pFontSampler || !bd->pFontTextureView)
    {
        ImGui_ImplDX11_InvalidateDeviceObjects();
        return false;
    }
    return true;
'@
if (($source.Split(@($original),[StringSplitOptions]::None)).Count -ne 2) { throw 'Pinned ImGui device-object tail differs; refusing build patch' }
$source = $source.Replace($original,$guard.Replace("`r`n","`n"))
$mapOriginal = @'
    if (device->Map(bd->pVB, 0, D3D11_MAP_WRITE_DISCARD, 0, &vtx_resource) != S_OK)
        return;
    if (device->Map(bd->pIB, 0, D3D11_MAP_WRITE_DISCARD, 0, &idx_resource) != S_OK)
        return;
'@
$mapReplacement = @'
#if defined(COMPANION_DX11_MAP_FAILURE_TEST)
    extern HRESULT CompanionTestMapBuffer(ID3D11DeviceContext*, ID3D11Buffer*, D3D11_MAPPED_SUBRESOURCE*);
    extern void CompanionTestUnmapBuffer(ID3D11DeviceContext*, ID3D11Buffer*);
    if (CompanionTestMapBuffer(device, bd->pVB, &vtx_resource) != S_OK)
#else
    if (device->Map(bd->pVB, 0, D3D11_MAP_WRITE_DISCARD, 0, &vtx_resource) != S_OK)
#endif
        return;
#if defined(COMPANION_DX11_MAP_FAILURE_TEST)
    if (CompanionTestMapBuffer(device, bd->pIB, &idx_resource) != S_OK)
#else
    if (device->Map(bd->pIB, 0, D3D11_MAP_WRITE_DISCARD, 0, &idx_resource) != S_OK)
#endif
    {
        // Companion: successful VB Map must be paired even when IB Map fails.
#if defined(COMPANION_DX11_MAP_FAILURE_TEST)
        CompanionTestUnmapBuffer(device, bd->pVB);
#else
        device->Unmap(bd->pVB, 0);
#endif
        return;
    }
'@
$mapOriginal = $mapOriginal.Replace("`r`n","`n")
if (($source.Split(@($mapOriginal),[StringSplitOptions]::None)).Count -ne 2) { throw 'Pinned ImGui map sequence differs; refusing build patch' }
$source = $source.Replace($mapOriginal,$mapReplacement.Replace("`r`n","`n"))
$unmapOriginal = "    device->Unmap(bd->pVB, 0);`n    device->Unmap(bd->pIB, 0);"
$unmapReplacement = @'
#if defined(COMPANION_DX11_MAP_FAILURE_TEST)
    CompanionTestUnmapBuffer(device, bd->pVB);
    CompanionTestUnmapBuffer(device, bd->pIB);
#else
    device->Unmap(bd->pVB, 0);
    device->Unmap(bd->pIB, 0);
#endif
'@
if (($source.Split(@($unmapOriginal),[StringSplitOptions]::None)).Count -ne 2) { throw 'Pinned ImGui unmap sequence differs; refusing build patch' }
$source = $source.Replace($unmapOriginal,$unmapReplacement.Replace("`r`n","`n"))
Set-Content -LiteralPath $Output -Value $source -Encoding utf8NoBOM
