#pragma once
#include <d3d11.h>
#include <wrl/client.h>
#include <array>

namespace companion::native_overlay {
using Microsoft::WRL::ComPtr;
// FL11_0: alle OM-Slots und Konflikte mit dem temporären Backbuffer prüfen.
class GraphicsState {
public:
    GraphicsState(ID3D11DeviceContext* context, ID3D11Texture2D* backbuffer) : context_(context) {
        ID3D11RenderTargetView* views[8]{}; ID3D11DepthStencilView* depth{};
        context_->OMGetRenderTargets(8,views,&depth); depth_.Attach(depth);
        for (UINT i = 0; i < 8; ++i) { targets_[i].Attach(views[i]); if (views[i]) count_ = i + 1; }
        if (count_ < 8) {
            ID3D11UnorderedAccessView* uavs[8]{};
            context_->OMGetRenderTargetsAndUnorderedAccessViews(0,nullptr,nullptr,count_,8 - count_,uavs);
            for (UINT i = 0; i < 8 - count_; ++i) if (uavs[i]) { supported_ = false; uavs[i]->Release(); }
        }
        ComPtr<ID3D11Resource> buffer; backbuffer->QueryInterface(IID_PPV_ARGS(&buffer));
        const auto check = [&](auto get) {
            ID3D11ShaderResourceView* values[D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT]{};
            (context_->*get)(0,D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT,values);
            for (auto* view : values) if (view) { ComPtr<ID3D11Resource> resource; view->GetResource(&resource); if (resource.Get() == buffer.Get()) supported_ = false; view->Release(); }
        };
        check(&ID3D11DeviceContext::VSGetShaderResources); check(&ID3D11DeviceContext::PSGetShaderResources);
        check(&ID3D11DeviceContext::GSGetShaderResources); check(&ID3D11DeviceContext::HSGetShaderResources);
        check(&ID3D11DeviceContext::DSGetShaderResources); check(&ID3D11DeviceContext::CSGetShaderResources);
        ID3D11UnorderedAccessView* values[8]{}; context_->CSGetUnorderedAccessViews(0,8,values);
        for (auto* view : values) if (view) { ComPtr<ID3D11Resource> resource; view->GetResource(&resource); if (resource.Get() == buffer.Get()) supported_ = false; view->Release(); }
    }
    bool supported() const { return supported_; }
    void begin(ID3D11RenderTargetView* view) {
        context_->GetPredication(&predicate_,&predicate_value_);
        context_->GSGetShader(&geometry_,gc_,&gn_);
        context_->HSGetShader(&hull_,hc_,&hn_); context_->DSGetShader(&domain_,dc_,&dn_); context_->CSGetShader(&compute_,cc_,&cn_);
        active_ = true;
        context_->SetPredication(nullptr,FALSE);
        // ImGui 1.91.9b released seine GS-Klasseninstanzen nicht. Eigenen
        // Zustand vollständig halten und seinem Backup nur null überlassen.
        context_->GSSetShader(nullptr,nullptr,0);
        context_->OMSetRenderTargets(1,&view,nullptr);
    }
    ~GraphicsState() {
        if (!active_) return;
        ID3D11RenderTargetView* views[8]{}; for (UINT i = 0; i < 8; ++i) views[i] = targets_[i].Get();
        context_->OMSetRenderTargets(count_,views,depth_.Get());
        context_->GSSetShader(geometry_,gc_,gn_);
        context_->HSSetShader(hull_,hc_,hn_); context_->DSSetShader(domain_,dc_,dn_); context_->CSSetShader(compute_,cc_,cn_);
        context_->SetPredication(predicate_.Get(),predicate_value_);
        if (geometry_) geometry_->Release(); if (hull_) hull_->Release(); if (domain_) domain_->Release(); if (compute_) compute_->Release();
        for (UINT i = 0; i < gn_; ++i) if (gc_[i]) gc_[i]->Release();
        for (UINT i = 0; i < hn_; ++i) if (hc_[i]) hc_[i]->Release();
        for (UINT i = 0; i < dn_; ++i) if (dc_[i]) dc_[i]->Release();
        for (UINT i = 0; i < cn_; ++i) if (cc_[i]) cc_[i]->Release();
    }
    GraphicsState(const GraphicsState&) = delete;
    GraphicsState& operator=(const GraphicsState&) = delete;
private:
    ID3D11DeviceContext* context_{};
    std::array<ComPtr<ID3D11RenderTargetView>,8> targets_;
    ComPtr<ID3D11DepthStencilView> depth_;
    ComPtr<ID3D11Predicate> predicate_;
    BOOL predicate_value_{};
    UINT count_{};
    bool supported_{true}, active_{};
    ID3D11GeometryShader* geometry_{}; ID3D11HullShader* hull_{}; ID3D11DomainShader* domain_{}; ID3D11ComputeShader* compute_{};
    ID3D11ClassInstance* gc_[256]{}; ID3D11ClassInstance* hc_[256]{}; ID3D11ClassInstance* dc_[256]{}; ID3D11ClassInstance* cc_[256]{};
    UINT gn_{256},hn_{256},dn_{256},cn_{256};
};
}
