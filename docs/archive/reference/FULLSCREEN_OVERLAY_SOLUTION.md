---
type: SPEC
status: partially-rejected
superseded_by: crates/companion-win/src/win_overlay.rs, docs/reference/INGAME_OVERLAYS.md
---

> Archived 2026-10-19. Paths and commands in this document describe an older repository layout.

> **Method 1 (DirectX/Vulkan overlay injection) is REJECTED**, per
> `docs/research/architecture/REJECTED_IDEAS.md` and `AGENTS.md` ("Strikt
> read-only gegenüber dem Spiel"). This document's own risk notes already agree:
> "DLL injection = HIGH RISK", "VANGUARD COMPATIBILITY UNKNOWN".
> **Method 3 (game config file modification) WAS adopted** as an opt-in command
> (`set_borderless_windowed` / `restore_game_config` in `src-tauri/src/game_config.rs`,
> PR #20, 2026-08-05): it writes `WindowMode=1` into `game.cfg` with a backup. This
> is a write to a game-owned file and sits in tension with the read-only principle —
> see `docs/DECISIONS.md` D-01 (open decision).
> The shipped solution is neither: `src-tauri/src/win_overlay.rs` uses pure
> window-manager calls (`WS_EX_LAYERED/NOACTIVATE/TOOLWINDOW/TOPMOST` +
> `SetWinEventHook`), detects exclusive fullscreen via
> `exclusive_fullscreen_signal()`, and emits the `overlay-hint` event so the user
> can switch the game to borderless. Kept as research context only.

# Fullscreen Overlay Solution Research

## Problem Statement

**Goal**: Display in-game overlays over League of Legends running in **true fullscreen mode** (not borderless windowed).

**Challenge**: Windows exclusive fullscreen applications take complete control of the display, preventing any window from appearing on top, including overlay windows with `always_on_top` flag.

**Observation**: Blitz.gg successfully shows overlays even in true fullscreen. Therefore, a solution exists.

---

## How Blitz.gg Likely Does It

### Method 1: DirectX/Vulkan Overlay Injection (Most Likely)

**How it works:**
- Hook into the game's rendering pipeline (DirectX 11/12)
- Inject overlay content directly into the game's render target
- Overlay becomes part of the game's own frame buffer

**Implementation:**
- Use a DirectX hook library (e.g., `MinHook`, `Detours`, or similar)
- Intercept `Present()` or `SwapBuffers()` calls
- Render overlay UI before the frame is presented

**Technologies:**
- C++ DLL injection
- DirectX 11/12 hooking
- ImGui or custom rendering for overlay UI

**Pros:**
- Works in true fullscreen
- Low latency
- High performance

**Cons:**
- **VANGUARD RISK**: Riot's anti-cheat may flag this as suspicious
- Complex implementation
- Requires low-level DirectX knowledge
- Potential game crashes if not done carefully

### Method 2: Force Borderless Windowed Mode

**How it works:**
- Detect when LoL starts
- Programmatically switch the game from fullscreen to borderless windowed
- Use standard `always_on_top` Tauri windows

**Implementation:**
```rust
// In game_watcher.rs
fn force_borderless_windowed(window_handle: HWND) {
    unsafe {
        // Remove WS_POPUP, add WS_OVERLAPPEDWINDOW
        let style = GetWindowLongW(window_handle, GWL_STYLE);
        let new_style = (style & !WS_POPUP as i32) | WS_OVERLAPPEDWINDOW as i32;
        SetWindowLongW(window_handle, GWL_STYLE, new_style);
        
        // Set window to screen size (borderless effect)
        let monitor = MonitorFromWindow(window_handle, MONITOR_DEFAULTTOPRIMARY);
        // ... get monitor resolution and set window bounds
    }
}
```

**Pros:**
- No DirectX injection required
- Vanguard-safe
- Easier to implement

**Cons:**
- Changes user's game settings without permission
- Some users report performance difference between fullscreen and borderless
- User might notice the switch

### Method 3: Game Config Modification

**How it works:**
- Modify LoL's game config file to force borderless windowed
- Config location: `C:\Riot Games\League of Legends\Config\game.cfg`

```ini
[General]
WindowMode=2  ; 0=Windowed, 1=Borderless, 2=Fullscreen
```

**Implementation:**
- Detect game installation path
- Backup original config
- Modify config before game starts
- Restore config after game ends (optional)

**Pros:**
- Clean solution
- No runtime manipulation
- Vanguard-safe

**Cons:**
- Requires file system access
- User's preference is overridden
- Needs to handle config format changes

### Method 4: Virtual Display Driver (Advanced)

**How it works:**
- Create a virtual display driver that intercepts fullscreen requests
- Game thinks it's in fullscreen, but actually in borderless

**Implementation:**
- Extremely complex
- Requires kernel-mode driver
- Windows driver signing required

**Pros:**
- Completely transparent to the game
- Works for any fullscreen application

**Cons:**
- **Extremely complex**
- Requires driver signing certificate ($$$)
- High Vanguard risk
- Not practical for this project

---

## Recommended Solution: Method 2 + Method 3 Hybrid

### Approach: Smart Borderless Conversion

1. **Detection Phase** (already implemented in `game_watcher.rs`):
   - Detect when LoL game window appears
   - Check current window mode

2. **User Consent**:
   - First time: Show a popup explaining the overlay requires borderless mode
   - Ask permission to switch
   - Remember user's choice in settings

3. **Config Modification**:
   - Before game starts (via LCU connection), modify `game.cfg`
   - Set `WindowMode=1` (borderless windowed)

4. **Runtime Fallback**:
   - If config modification fails, use Method 2 (force borderless via Win32 API)

5. **Overlay Display**:
   - Use standard Tauri `always_on_top` windows
   - Position overlay correctly on screen

### Implementation Steps

#### Step 1: Add Config Path Detection

```rust
// src-tauri/src/game_config.rs (new file)
use std::path::PathBuf;
use std::fs;

pub fn get_lol_config_path() -> Option<PathBuf> {
    // Try common installation paths
    let paths = vec![
        "C:\\Riot Games\\League of Legends\\Config\\game.cfg",
        "C:\\Program Files\\Riot Games\\League of Legends\\Config\\game.cfg",
        // Add more paths
    ];
    
    for path in paths {
        let p = PathBuf::from(path);
        if p.exists() {
            return Some(p);
        }
    }
    
    None
}

pub fn set_borderless_windowed() -> Result<(), String> {
    let config_path = get_lol_config_path()
        .ok_or("Could not find LoL config file")?;
    
    let content = fs::read_to_string(&config_path)
        .map_err(|e| format!("Failed to read config: {}", e))?;
    
    let new_content = content
        .lines()
        .map(|line| {
            if line.starts_with("WindowMode=") {
                "WindowMode=1".to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    
    fs::write(&config_path, new_content)
        .map_err(|e| format!("Failed to write config: {}", e))?;
    
    Ok(())
}
```

#### Step 2: Add User Consent UI

```javascript
// ui/settings.js - Add new setting
function renderOverlaySettings() {
  const section = el("div", "settings-section");
  
  const checkbox = el("input");
  checkbox.type = "checkbox";
  checkbox.id = "allow-borderless-conversion";
  checkbox.checked = getSetting("allowBorderlessConversion", false);
  
  const label = el("label");
  label.htmlFor = "allow-borderless-conversion";
  label.textContent = "Erlaube Umstellung auf Vollbild-Fenstermodus für Overlays";
  
  const hint = el("div", "settings-hint");
  hint.textContent = "Overlays funktionieren nur im Vollbild-Fenstermodus. " +
    "Dies ändert deine Spieleinstellung automatisch.";
  
  checkbox.addEventListener("change", () => {
    setSetting("allowBorderlessConversion", checkbox.checked);
  });
  
  section.appendChild(checkbox);
  section.appendChild(label);
  section.appendChild(hint);
  
  return section;
}
```

#### Step 3: Integrate into Game Watcher

```rust
// src-tauri/src/game_watcher.rs
use crate::game_config;

// When game starts:
if state.settings.allow_borderless_conversion {
    if let Err(e) = game_config::set_borderless_windowed() {
        eprintln!("Failed to set borderless mode: {}", e);
        // Fall back to runtime window manipulation
        force_borderless_via_winapi(game_window_handle);
    }
}
```

#### Step 4: Win32 API Fallback

```rust
// src-tauri/src/window_utils.rs (new file)
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::Foundation::*;

pub fn force_borderless_windowed(hwnd: HWND) -> Result<(), String> {
    unsafe {
        // Get current style
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        
        // Remove popup style, add overlapped window
        let new_style = (style & !(WS_POPUP.0 as i32)) | WS_OVERLAPPEDWINDOW.0 as i32;
        SetWindowLongW(hwnd, GWL_STYLE, new_style);
        
        // Get monitor dimensions
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut monitor_info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        
        if GetMonitorInfoW(monitor, &mut monitor_info).is_ok() {
            let width = monitor_info.rcMonitor.right - monitor_info.rcMonitor.left;
            let height = monitor_info.rcMonitor.bottom - monitor_info.rcMonitor.top;
            
            // Set window to full screen size (borderless effect)
            SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                width,
                height,
                SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            )?;
        }
        
        Ok(())
    }
}
```

---

## Alternative: DirectX Overlay (Advanced)

If the borderless solution doesn't work or user feedback demands true fullscreen support, here's the DirectX approach:

### Research: Popular Overlay Libraries

1. **Discord/OBS Overlay Method**:
   - Use DirectX hooking (same as OBS, Discord overlay)
   - Libraries: `kiero`, `ImGui`, `MinHook`

2. **Implementation Complexity**: HIGH
   - Requires C++ expertise
   - DirectX 11/12 knowledge
   - Risk of game crashes
   - **VANGUARD COMPATIBILITY UNKNOWN**

3. **Vanguard Risk Assessment**:
   - DLL injection = HIGH RISK
   - DirectX hooking = MEDIUM-HIGH RISK
   - Riot has banned overlay apps before
   - Need to research if Blitz has special permission from Riot

### If Going This Route:

1. **Research first**: Contact Riot Developer Relations
2. **Ask explicitly**: "Is DirectX overlay injection allowed?"
3. **Get written permission** if possible
4. **Test extensively** with Vanguard enabled

---

## Implementation Priority

### Phase 1: Low-Risk Solution (IMMEDIATE)
1. ✅ Implement config file modification
2. ✅ Add user consent UI in settings
3. ✅ Test with borderless windowed mode
4. ✅ Document for users

### Phase 2: Fallback (IF NEEDED)
1. Win32 API runtime window manipulation
2. More robust config parsing
3. Handle different LoL installation paths

### Phase 3: Research Advanced (FUTURE)
1. Contact Riot Developer Relations
2. Research Blitz.gg's actual implementation
3. Evaluate DirectX overlay if explicitly allowed by Riot

---

## Immediate Action Items

1. **Create new file**: `src-tauri/src/game_config.rs`
2. **Add Win32 dependencies** to `Cargo.toml`:
   ```toml
   [dependencies]
   windows = { version = "0.52", features = [
       "Win32_UI_WindowsAndMessaging",
       "Win32_Foundation",
       "Win32_Graphics_Gdi"
   ]}
   ```
3. **Add settings UI** for borderless consent
4. **Integrate into game watcher**
5. **Test thoroughly**

---

## User Communication

Add to settings page:
```
📺 In-Game Overlays

Overlays können nur im Vollbild-Fenstermodus angezeigt werden.
League of Legends läuft standardmäßig im exklusiven Vollbildmodus,
der Overlays blockiert.

[ ] Automatisch in Vollbild-Fenstermodus umschalten
    (Kein Performance-Unterschied bei modernen PCs)

Hinweis: Dies ändert deine Spieleinstellung. Du kannst es jederzeit
in den LoL-Einstellungen zurückändern.
```

---

## Next Steps

Should I proceed with implementing **Phase 1** (config modification + user consent)?
