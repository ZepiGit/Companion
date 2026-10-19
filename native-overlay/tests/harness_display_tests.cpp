#include "harness_display.h"
#include <iostream>
using namespace companion::native_overlay;
namespace {
DesktopMode original_mode() {
    DesktopMode result; result.device_name = L"OWN-PRIMARY"; result.mode.dmSize = sizeof(DEVMODEW);
    result.mode.dmPelsWidth = 2560; result.mode.dmPelsHeight = 1440; result.mode.dmBitsPerPel = 32;
    result.mode.dmDisplayFrequency = 144; result.mode.dmDisplayOrientation = DMDO_90;
    result.mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL | DM_DISPLAYFREQUENCY | DM_DISPLAYORIENTATION;
    return result;
}
}
int main() {
    const auto original = original_mode(); unsigned applied{};
    auto current = original;
    auto query = [&](const std::wstring& name) -> std::optional<DesktopMode> {
        if (name != original.device_name) return {}; return current;
    };
    auto apply = [&](const DesktopMode& saved, DWORD flags) {
        ++applied;
        if (flags != 0 || !same_desktop_mode(saved,original) || saved.mode.dmFields != original.mode.dmFields) return DISP_CHANGE_BADPARAM;
        current = saved; return DISP_CHANGE_SUCCESSFUL;
    };
    const auto same = restore_desktop_mode(original,query,apply);
    if (!same.restored || same.attempted || same.api_result || applied) return 1;
    std::cout << "PASS unchanged desktop never invokes display mutation\n";
    current.mode.dmPelsWidth = 1920; current.mode.dmPelsHeight = 1080;
    const auto changed = restore_desktop_mode(original,query,apply);
    if (!changed.restored || !changed.attempted || changed.api_result != DISP_CHANGE_SUCCESSFUL || applied != 1) return 2;
    std::cout << "PASS dimension change restores exact own primary mode with flags zero\n";
    current.mode.dmDisplayFrequency = 60; current.mode.dmDisplayOrientation = DMDO_DEFAULT;
    const auto rotated = restore_desktop_mode(original,query,apply);
    if (!rotated.restored || applied != 2 || current.mode.dmDisplayFrequency != 144 || current.mode.dmDisplayOrientation != DMDO_90) return 3;
    std::cout << "PASS original refresh and orientation are preserved\n";
    auto missing_query = [](const std::wstring&) -> std::optional<DesktopMode> { return {}; };
    const auto missing = restore_desktop_mode(original,missing_query,apply);
    if (missing.restored || missing.attempted || applied != 2) return 4;
    std::cout << "PASS failed current-mode query cannot trigger a blind restore\n";
    current.mode.dmPelsWidth = 1920;
    const auto failed = restore_desktop_mode(original,query,[](const DesktopMode&,DWORD) { return DISP_CHANGE_FAILED; });
    if (failed.restored || !failed.attempted || failed.api_result != DISP_CHANGE_FAILED) return 5;
    std::cout << "PASS failed restore retains exact API result and changed mode\n";
    const auto absent = restore_desktop_mode({},query,apply);
    if (absent.restored || absent.attempted || applied != 2) return 6;
    std::cout << "PASS absent original mode cannot mutate a display\n";
    return 0;
}
