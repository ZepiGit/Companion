#pragma once
#include <windows.h>
#include <optional>
#include <string>

namespace companion::native_overlay {
struct DesktopMode {
    std::wstring device_name;
    DEVMODEW mode{};
};
inline std::optional<DesktopMode> read_desktop_mode(const std::wstring& device_name) {
    DesktopMode result; result.device_name = device_name; result.mode.dmSize = sizeof(result.mode);
    if (device_name.empty() || !EnumDisplaySettingsW(device_name.c_str(),ENUM_CURRENT_SETTINGS,&result.mode)
        || !result.mode.dmPelsWidth || !result.mode.dmPelsHeight) return {};
    result.mode.dmDriverExtra = 0;
    return result;
}
inline std::optional<DesktopMode> read_primary_desktop_mode() {
    MONITORINFOEXW monitor{}; monitor.cbSize = sizeof(monitor);
    if (!GetMonitorInfoW(MonitorFromPoint({0,0},MONITOR_DEFAULTTOPRIMARY),&monitor) || !(monitor.dwFlags & MONITORINFOF_PRIMARY)) return {};
    return read_desktop_mode(monitor.szDevice);
}
inline bool same_desktop_mode(const DesktopMode& left, const DesktopMode& right) {
    return left.device_name == right.device_name && left.mode.dmPelsWidth == right.mode.dmPelsWidth
        && left.mode.dmPelsHeight == right.mode.dmPelsHeight && left.mode.dmBitsPerPel == right.mode.dmBitsPerPel
        && left.mode.dmDisplayFrequency == right.mode.dmDisplayFrequency
        && left.mode.dmDisplayOrientation == right.mode.dmDisplayOrientation
        && left.mode.dmDisplayFlags == right.mode.dmDisplayFlags
        && left.mode.dmDisplayFixedOutput == right.mode.dmDisplayFixedOutput;
}
struct DesktopRestoreResult {
    std::optional<DesktopMode> after;
    std::optional<LONG> api_result;
    bool attempted{}, restored{};
};
// Nur der eigene Harness verwendet diese Änderung. Kein Registry-Update und
// kein anderer Monitor: Name und vollständiger Modus stammen vom Startzustand.
template<class Query, class Apply>
DesktopRestoreResult restore_desktop_mode(const std::optional<DesktopMode>& original, Query query, Apply apply) {
    DesktopRestoreResult result;
    if (!original) return result;
    result.after = query(original->device_name);
    if (!result.after) return result;
    if (same_desktop_mode(*original,*result.after)) { result.restored = true; return result; }
    result.attempted = true;
    result.api_result = apply(*original,0);
    result.after = query(original->device_name);
    result.restored = result.api_result == DISP_CHANGE_SUCCESSFUL && result.after && same_desktop_mode(*original,*result.after);
    return result;
}
inline DesktopRestoreResult restore_desktop_mode(const std::optional<DesktopMode>& original) {
    return restore_desktop_mode(original,read_desktop_mode,[](const DesktopMode& saved, DWORD flags) {
        auto mode = saved.mode;
        return ChangeDisplaySettingsExW(saved.device_name.c_str(),&mode,nullptr,flags,nullptr);
    });
}
}
