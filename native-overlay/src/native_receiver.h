#pragma once
#include "model.h"
#include "platform.h"
#include <atomic>
#include <array>
#include <memory>

namespace companion::native_overlay {
// JSON und Zustandsmutation laufen ausschließlich im Reader. Present übernimmt
// nur einen unveränderlichen Snapshot mit try_lock und prüft dessen Fristen neu.
class NativeReceiver {
public:
    explicit NativeReceiver(HANDLE stop) : stop_(stop), published_(std::make_shared<Model>()) {}
    Frame frame(double width, double height, double x, double y, double physical_width, double physical_height) {
        std::shared_ptr<const Model> value;
        { const std::unique_lock lock(publication_mutex_,std::try_to_lock); if (!lock.owns_lock()) return {}; value = published_; }
        return value->frame(wall_ms(),tick_ms(),width,height,x,y,physical_width,physical_height);
    }
    void presented() { last_presented_.store(tick_ms(),std::memory_order_relaxed); }
    void run(bool fixture) {
        const auto name = pipe_name(fixture);
        if (name.empty()) { last_error = ERROR_NO_TOKEN; return; }
        while (!stopping()) {
            if (!fresh()) { if (WaitForSingleObject(stop_,100) == WAIT_OBJECT_0) return; continue; }
            const auto pipe = CreateFileW(name.c_str(),GENERIC_READ,0,nullptr,OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,nullptr);
            if (pipe == INVALID_HANDLE_VALUE) { last_error = GetLastError(); if (WaitForSingleObject(stop_,250) == WAIT_OBJECT_0) return; continue; }
            model_.disconnect(); publish(); connected = true; last_error = 0;
            read_connection(pipe);
            connected = false; CloseHandle(pipe); model_.disconnect(); publish();
            if (WaitForSingleObject(stop_,100) == WAIT_OBJECT_0) return;
        }
    }
    std::atomic<DWORD> last_error{};
    std::atomic<bool> connected{};
    std::atomic<std::uint64_t> accepted_packets{};
private:
    bool stopping() const { return WaitForSingleObject(stop_,0) == WAIT_OBJECT_0; }
    bool fresh() const { const auto time = last_presented_.load(std::memory_order_relaxed); return time && tick_ms() - time < evidence_ttl_ms; }
    void publish() {
        auto value = std::make_shared<Model>(model_);
        const std::lock_guard guard(publication_mutex_); published_ = std::move(value);
    }
    void read_connection(HANDLE pipe) {
        const auto event = CreateEventW(nullptr,TRUE,FALSE,nullptr);
        if (!event) { last_error = GetLastError(); return; }
        std::array<char,4096> bytes{};
        std::string pending;
        while (!stopping() && fresh()) {
            ResetEvent(event); OVERLAPPED operation{}; operation.hEvent = event; DWORD read{};
            if (!ReadFile(pipe,bytes.data(),static_cast<DWORD>(bytes.size()),&read,&operation)) {
                if (GetLastError() != ERROR_IO_PENDING) { last_error = GetLastError(); break; }
                const HANDLE waits[2]{stop_,event};
                DWORD wait = WAIT_TIMEOUT;
                const auto began = tick_ms();
                while (fresh() && tick_ms() - began < 1500 && (wait = WaitForMultipleObjects(2,waits,FALSE,100)) == WAIT_TIMEOUT) {}
                if (wait != WAIT_OBJECT_0 + 1) {
                    CancelIoEx(pipe,&operation); GetOverlappedResult(pipe,&operation,&read,TRUE); break;
                }
                if (!GetOverlappedResult(pipe,&operation,&read,FALSE)) { last_error = GetLastError(); break; }
            }
            if (!read) break;
            pending.append(bytes.data(),read);
            bool invalid = false;
            for (;;) {
                const auto end = pending.find('\n'); if (end == std::string::npos) break;
                if (end + 1 > max_packet_bytes) { invalid = true; break; }
                const auto line = pending.substr(0,end); pending.erase(0,end + 1);
                if (!model_.accept(line,wall_ms(),tick_ms())) { invalid = true; break; }
                ++accepted_packets; publish();
            }
            if (invalid || pending.size() >= max_packet_bytes) { last_error = ERROR_INVALID_DATA; break; }
        }
        CloseHandle(event);
    }
    HANDLE stop_{};
    std::atomic<std::uint64_t> last_presented_{};
    Model model_;
    std::mutex publication_mutex_;
    std::shared_ptr<const Model> published_;
};
}
