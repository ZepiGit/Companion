#pragma once
#include <atomic>
#include <cstdint>
namespace companion::native_overlay {
struct ResourceTicket {
    std::uint64_t serial{}, cookie{};
    explicit operator bool() const { return serial && cookie; }
};
// begin/observe/invalidate laufen unter dem kurzen request_mutex. Worker darf
// die monotonen Epochwerte lesen; ein altes Reset löscht keine neuere Bindung.
class ResourceBinding {
public:
    ResourceTicket begin(std::uint64_t cookie) {
        const auto serial = ++serial_; cookie_ = cookie; return {serial,cookie};
    }
    ResourceTicket observe(std::uint64_t cookie) const { return cookie && cookie_ == cookie ? ResourceTicket{serial_.load(),cookie} : ResourceTicket{}; }
    bool invalidate(ResourceTicket ticket) {
        if (!ticket || ticket.serial != serial_ || ticket.cookie != cookie_) return false;
        invalidated_ = ticket.serial; cookie_ = 0; return true;
    }
    bool valid(ResourceTicket ticket) const { return ticket && ticket.serial == serial_ && ticket.cookie == cookie_ && ticket.serial > invalidated_; }
    bool must_reset(ResourceTicket active) const { return active && active.serial <= invalidated_; }
    std::uint64_t invalidated() const { return invalidated_.load(); }
    std::uint64_t cookie() const { return cookie_.load(); }
private:
    std::atomic<std::uint64_t> serial_{}, cookie_{}, invalidated_{};
};
}
