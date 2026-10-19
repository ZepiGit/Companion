#pragma once
#include "model.h"
#include "platform.h"
#include <array>
#include <atomic>

namespace companion::native_overlay {
class Receiver {
public:
    Frame frame(double width, double height, double x, double y, double physical_width, double physical_height) {
        const std::unique_lock guard(mutex_,std::try_to_lock);
        if (!guard.owns_lock()) return {};
        return model_.frame(wall_ms(),tick_ms(),width,height,x,y,physical_width,physical_height);
    }
    void rendered() { last_render_.store(tick_ms(),std::memory_order_relaxed); }
    void run(bool fixture) {
        const auto name = pipe_name(fixture);
        if (name.empty()) { diagnostic("receiver own-token failed"); return; }
        for (;;) {
            if (!render_fresh()) { Sleep(100); continue; }
            const auto pipe = CreateFileW(name.c_str(),GENERIC_READ,0,nullptr,OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,nullptr);
            if (pipe == INVALID_HANDLE_VALUE) { Sleep(250); continue; }
            { const std::lock_guard guard(mutex_); model_.disconnect(); }
            diagnostic("receiver connected");
            read_connection(pipe);
            CloseHandle(pipe);
            { const std::lock_guard guard(mutex_); model_.disconnect(); }
            diagnostic("receiver disconnected");
            Sleep(250);
        }
    }
private:
    bool render_fresh() const {
        const auto rendered_at = last_render_.load(std::memory_order_relaxed);
        return rendered_at && tick_ms() - rendered_at < evidence_ttl_ms;
    }
    void read_connection(HANDLE pipe) {
        const auto event = CreateEventW(nullptr,TRUE,FALSE,nullptr);
        if (!event) return;
        std::string pending;
        std::array<char,4096> bytes{};
        bool first = true;
        for (;;) {
            if (!render_fresh()) break;
            OVERLAPPED operation{}; operation.hEvent = event; ResetEvent(event);
            DWORD read{};
            const auto result = ReadFile(pipe,bytes.data(),static_cast<DWORD>(bytes.size()),&read,&operation);
            if (!result) {
                if (GetLastError() != ERROR_IO_PENDING) break;
                if (WaitForSingleObject(event,1500) != WAIT_OBJECT_0) {
                    CancelIoEx(pipe,&operation); GetOverlappedResult(pipe,&operation,&read,TRUE); break;
                }
                if (!GetOverlappedResult(pipe,&operation,&read,FALSE)) break;
            }
            if (!read) break;
            pending.append(bytes.data(),read);
            for (;;) {
                const auto end = pending.find('\n');
                if (end == std::string::npos) break;
                if (end + 1 > max_packet_bytes) { pending.clear(); CloseHandle(event); return; }
                const auto line = pending.substr(0,end); pending.erase(0,end + 1);
                bool accepted;
                { const std::lock_guard guard(mutex_); accepted = model_.accept(line,wall_ms(),tick_ms()); }
                if (!accepted) { CloseHandle(event); return; }
                if (first) { diagnostic("receiver protocol1 snapshot accepted"); first = false; }
            }
            if (pending.size() >= max_packet_bytes) break;
        }
        // Eine unvollständige Zeile wird bei Reconnect nie übernommen.
        CloseHandle(event);
    }
    std::mutex mutex_;
    Model model_;
    std::atomic<std::uint64_t> last_render_{};
};
}
