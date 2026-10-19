#pragma once
#include <atomic>
#include <cstdint>
#include <mutex>

namespace companion::native_overlay {
// Present wartet niemals auf unseren Lock. Resize sperrt neue Draws zuerst,
// wartet nur auf den laufenden Draw und gibt den Lock vor DXGI wieder frei.
class RenderGate {
public:
    class Update {
    public:
        explicit Update(RenderGate& gate) : lock_(gate.mutex_) {}
    private:
        std::unique_lock<std::mutex> lock_;
    };
    class Draw {
    public:
        explicit Draw(RenderGate& gate) : gate_(gate), lock_(gate.mutex_,std::defer_lock) {
            if (draw_depth_ || gate_.resizes_.load(std::memory_order_acquire)) return;
            if (!lock_.try_lock()) return;
            if (gate_.resizes_.load(std::memory_order_acquire)) { lock_.unlock(); return; }
            ++draw_depth_; active_ = true;
        }
        ~Draw() { if (active_) --draw_depth_; }
        explicit operator bool() const { return active_; }
        Draw(const Draw&) = delete;
        Draw& operator=(const Draw&) = delete;
    private:
        RenderGate& gate_;
        std::unique_lock<std::mutex> lock_;
        bool active_{};
    };
    class Resize {
    public:
        explicit Resize(RenderGate& gate) : gate_(gate) {
            gate_.resizes_.fetch_add(1,std::memory_order_acq_rel);
            if (draw_depth_) { reentrant_ = true; return; }
            // Nur diese Synchronisation wartet; der Originalaufruf gehört
            // ausdrücklich nicht unter diesen Lock.
            const std::lock_guard guard(gate_.mutex_);
        }
        ~Resize() { gate_.resizes_.fetch_sub(1,std::memory_order_acq_rel); }
        bool reentrant_draw() const { return reentrant_; }
        Resize(const Resize&) = delete;
        Resize& operator=(const Resize&) = delete;
    private:
        RenderGate& gate_;
        bool reentrant_{};
    };
    std::uint32_t resizes() const { return resizes_.load(std::memory_order_acquire); }
private:
    inline static thread_local unsigned draw_depth_{};
    std::mutex mutex_;
    std::atomic<std::uint32_t> resizes_{};
};
}
