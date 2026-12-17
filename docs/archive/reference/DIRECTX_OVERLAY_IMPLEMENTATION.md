---
type: SPEC
status: rejected
superseded_by: crates/companion-win/src/win_overlay.rs, docs/reference/INGAME_OVERLAYS.md
---

> Archived 2026-10-19. Paths and commands in this document describe an older repository layout.

> **REJECTED — historical exploration, not a plan of record.**
> The approach below (MinHook, DLL injection into the LoL process, DirectX
> `Present()`/`SwapChain` hooks) is explicitly rejected by
> `docs/research/architecture/REJECTED_IDEAS.md` ("Anti-Cheat-Handlung /
> Memory-Read / Injection … strikt abgelehnt") and by `AGENTS.md` ("Strikt
> read-only gegenüber dem Spiel"). The shipped implementation chose the opposite
> and says so in code: `src-tauri/src/win_overlay.rs` — "Bewusst NICHT enthalten
> (Sicherheits-Leitplanke): keine Prozess-Injection, keine DirectX/Vulkan-Hooks,
> kein Lesen/Schreiben im LoL-Prozess." Exclusive fullscreen is handled by
> detecting it and emitting the `overlay-hint` event, not by injecting.
> Kept for protocol/licensing understanding only (§4.2). Do not implement.

# DirectX Overlay Injection - Implementation Plan

## Requirement Change
**User wants TRUE FULLSCREEN overlays, not borderless windowed workaround.**

This means we need DirectX/Vulkan overlay injection like Blitz.gg uses.

---

## DirectX Overlay Implementation

### Technology Stack

#### Core Libraries
1. **MinHook** - Function hooking library
   - Intercepts DirectX `Present()` calls
   - Widely used, stable, battle-tested

2. **ImGui** - Immediate mode GUI
   - Fast, efficient rendering
   - Perfect for overlays
   - Used by many game overlays

3. **D3D11/D3D12 Headers**
   - DirectX 11/12 API
   - League uses DX11 primarily

### Architecture

```
┌─────────────────────────────────────┐
│   Tauri Main App                     │
│   (Electron-like, runs separately)   │
└──────────────┬──────────────────────┘
               │
               ├─ Shared Memory IPC
               │
┌──────────────▼──────────────────────┐
│   Overlay DLL (Injected into LoL)   │
│                                      │
│   ┌────────────────────────────┐   │
│   │  MinHook                    │   │
│   │  - Hook Present()           │   │
│   │  - Hook SwapChain           │   │
│   └─────────┬──────────────────┘   │
│             │                        │
│   ┌─────────▼──────────────────┐   │
│   │  ImGui Renderer             │   │
│   │  - Draw overlay UI          │   │
│   │  - Handle input             │   │
│   └─────────┬──────────────────┘   │
│             │                        │
│   ┌─────────▼──────────────────┐   │
│   │  Overlay Content            │   │
│   │  - Champion stats           │   │
│   │  - Runes                    │   │
│   │  - Timers                   │   │
│   └─────────────────────────────┘   │
└─────────────────────────────────────┘
```

---

## Implementation Steps

### Phase 1: DLL Injection Framework

#### 1.1 Create Overlay DLL Project
```cpp
// overlay_dll/src/main.cpp
#include <Windows.h>
#include <d3d11.h>
#include "MinHook.h"
#include "imgui.h"
#include "imgui_impl_dx11.h"
#include "imgui_impl_win32.h"

// Shared memory for IPC with Tauri app
struct OverlayData {
    bool enabled;
    char champion_name[64];
    int rune_ids[6];
    float item_timers[6];
    // ... more data
};

HMODULE g_hModule = nullptr;
OverlayData* g_SharedData = nullptr;

// DirectX 11 hooks
typedef HRESULT(__stdcall* Present_t)(IDXGISwapChain*, UINT, UINT);
Present_t g_OriginalPresent = nullptr;

HRESULT __stdcall HookedPresent(IDXGISwapChain* pSwapChain, UINT SyncInterval, UINT Flags) {
    static bool initialized = false;
    
    if (!initialized) {
        // Initialize ImGui
        ID3D11Device* device = nullptr;
        pSwapChain->GetDevice(__uuidof(ID3D11Device), (void**)&device);
        
        ImGui::CreateContext();
        ImGui_ImplWin32_Init(GetActiveWindow());
        ImGui_ImplDX11_Init(device, device->GetImmediateContext());
        
        initialized = true;
    }
    
    // Start ImGui frame
    ImGui_ImplDX11_NewFrame();
    ImGui_ImplWin32_NewFrame();
    ImGui::NewFrame();
    
    // Render overlay content
    if (g_SharedData && g_SharedData->enabled) {
        RenderOverlay();
    }
    
    // Render ImGui
    ImGui::Render();
    ImGui_ImplDX11_RenderDrawData(ImGui::GetDrawData());
    
    // Call original Present
    return g_OriginalPresent(pSwapChain, SyncInterval, Flags);
}

void RenderOverlay() {
    ImGui::SetNextWindowPos(ImVec2(10, 10));
    ImGui::SetNextWindowSize(ImVec2(300, 400));
    
    if (ImGui::Begin("LoL Companion Overlay", nullptr, 
        ImGuiWindowFlags_NoCollapse | ImGuiWindowFlags_NoResize)) {
        
        if (g_SharedData) {
            ImGui::Text("Champion: %s", g_SharedData->champion_name);
            ImGui::Separator();
            
            ImGui::Text("Runes:");
            for (int i = 0; i < 6; i++) {
                if (g_SharedData->rune_ids[i] != 0) {
                    ImGui::BulletText("Rune %d", g_SharedData->rune_ids[i]);
                }
            }
            
            ImGui::Separator();
            ImGui::Text("Item Timers:");
            for (int i = 0; i < 6; i++) {
                if (g_SharedData->item_timers[i] > 0) {
                    ImGui::Text("Item %d: %.1fs", i, g_SharedData->item_timers[i]);
                }
            }
        }
        
        ImGui::End();
    }
}

BOOL APIENTRY DllMain(HMODULE hModule, DWORD ul_reason_for_call, LPVOID lpReserved) {
    switch (ul_reason_for_call) {
    case DLL_PROCESS_ATTACH:
        g_hModule = hModule;
        DisableThreadLibraryCalls(hModule);
        
        // Initialize MinHook
        MH_Initialize();
        
        // Find DirectX functions
        // (Need to scan for D3D11 Present in memory)
        
        // Create shared memory mapping
        HANDLE hMapFile = CreateFileMappingA(
            INVALID_HANDLE_VALUE,
            nullptr,
            PAGE_READWRITE,
            0,
            sizeof(OverlayData),
            "LoLCompanionOverlayData"
        );
        
        if (hMapFile) {
            g_SharedData = (OverlayData*)MapViewOfFile(
                hMapFile,
                FILE_MAP_ALL_ACCESS,
                0, 0,
                sizeof(OverlayData)
            );
        }
        
        break;
        
    case DLL_PROCESS_DETACH:
        // Cleanup
        if (g_SharedData) {
            UnmapViewOfFile(g_SharedData);
        }
        
        MH_Uninitialize();
        break;
    }
    return TRUE;
}
```

#### 1.2 CMakeLists.txt for Overlay DLL
```cmake
cmake_minimum_required(VERSION 3.20)
project(lol_companion_overlay)

set(CMAKE_CXX_STANDARD 17)

# Dependencies
add_subdirectory(external/minhook)
add_subdirectory(external/imgui)

# Overlay DLL
add_library(overlay SHARED
    src/main.cpp
    src/dx11_hook.cpp
    src/overlay_renderer.cpp
)

target_link_libraries(overlay
    minhook
    imgui
    d3d11
    dxgi
)

target_include_directories(overlay PRIVATE
    external/minhook/include
    external/imgui
)
```

---

### Phase 2: DLL Injection from Rust

#### 2.1 Add Injection Module
```rust
// src-tauri/src/dll_injector.rs
use std::ffi::CString;
use std::path::PathBuf;
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;

pub struct DllInjector;

impl DllInjector {
    /// Inject overlay DLL into League of Legends process
    pub fn inject_into_lol(dll_path: &PathBuf) -> Result<(), String> {
        // Find League process
        let process_id = Self::find_lol_process()?;
        
        // Open process with required permissions
        let process_handle = unsafe {
            OpenProcess(
                PROCESS_CREATE_THREAD | PROCESS_VM_OPERATION | PROCESS_VM_WRITE,
                false,
                process_id,
            )
        }.map_err(|e| format!("Failed to open process: {:?}", e))?;
        
        // Allocate memory for DLL path in target process
        let dll_path_str = dll_path.to_string_lossy();
        let dll_path_bytes = dll_path_str.as_bytes();
        
        let remote_memory = unsafe {
            VirtualAllocEx(
                process_handle,
                None,
                dll_path_bytes.len() + 1,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        };
        
        if remote_memory.is_null() {
            return Err("Failed to allocate memory in target process".to_string());
        }
        
        // Write DLL path to target process
        let mut bytes_written = 0;
        unsafe {
            WriteProcessMemory(
                process_handle,
                remote_memory,
                dll_path_bytes.as_ptr() as *const _,
                dll_path_bytes.len(),
                Some(&mut bytes_written),
            )
        }.map_err(|e| format!("Failed to write memory: {:?}", e))?;
        
        // Get LoadLibraryA address
        let kernel32 = unsafe {
            GetModuleHandleA(s!("kernel32.dll"))
        }.map_err(|e| format!("Failed to get kernel32: {:?}", e))?;
        
        let load_library_addr = unsafe {
            GetProcAddress(kernel32, s!("LoadLibraryA"))
        }.ok_or("Failed to get LoadLibraryA address")?;
        
        // Create remote thread to call LoadLibraryA
        let thread_handle = unsafe {
            CreateRemoteThread(
                process_handle,
                None,
                0,
                Some(std::mem::transmute(load_library_addr)),
                Some(remote_memory),
                0,
                None,
            )
        }.map_err(|e| format!("Failed to create remote thread: {:?}", e))?;
        
        // Wait for injection to complete
        unsafe {
            WaitForSingleObject(thread_handle, 5000);
            CloseHandle(thread_handle);
            VirtualFreeEx(process_handle, remote_memory, 0, MEM_RELEASE);
            CloseHandle(process_handle);
        }
        
        Ok(())
    }
    
    fn find_lol_process() -> Result<u32, String> {
        // Find "League of Legends.exe" process
        let snapshot = unsafe {
            CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
        }.map_err(|e| format!("Failed to create snapshot: {:?}", e))?;
        
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        
        unsafe {
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let exe_name = String::from_utf16_lossy(&entry.szExeFile);
                    if exe_name.to_lowercase().contains("league of legends") {
                        CloseHandle(snapshot);
                        return Ok(entry.th32ProcessID);
                    }
                    
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            
            CloseHandle(snapshot);
        }
        
        Err("League of Legends process not found".to_string())
    }
}
```

#### 2.2 Tauri Command for Injection
```rust
// src-tauri/src/main.rs

#[tauri::command]
fn enable_fullscreen_overlay(app: AppHandle) -> Result<(), String> {
    // Get DLL path from resources
    let dll_path = app.path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("overlay.dll");
    
    if !dll_path.exists() {
        return Err("Overlay DLL not found".to_string());
    }
    
    // Inject DLL into League process
    dll_injector::DllInjector::inject_into_lol(&dll_path)?;
    
    Ok(())
}

#[tauri::command]
fn update_overlay_data(data: OverlayData) -> Result<(), String> {
    // Write to shared memory
    overlay_ipc::write_shared_memory(data)
}
```

---

### Phase 3: Vanguard Compatibility

**CRITICAL**: Riot Vanguard will detect DLL injection and may ban the account.

#### Options:
1. **Get Riot's Permission** (RECOMMENDED)
   - Contact Riot Developer Relations
   - Ask explicitly about overlay tools
   - Get written approval if possible

2. **Sign the DLL** (Required)
   - Get code signing certificate
   - Sign the overlay DLL
   - Makes it look more legitimate to Vanguard

3. **Kernel-Mode Driver** (Advanced, risky)
   - Even more complex
   - Requires driver signing
   - Higher ban risk

#### Safer Alternative: Wait for Riot Approval
Blitz.gg likely has:
- Partnership with Riot
- Special permission for overlay
- Or uses a method Riot explicitly allows

**RECOMMENDATION**: Implement borderless windowed first (already done), then contact Riot before implementing DirectX injection.

---

## Implementation Timeline

### Immediate (Already Done) ✅
- Borderless windowed mode conversion
- Backend fully implemented
- Safe, no ban risk

### Phase 1 (1-2 weeks)
- Build overlay DLL with MinHook + ImGui
- Test injection into test DirectX app
- Verify rendering works

### Phase 2 (3-5 days)
- Implement Rust DLL injector
- Shared memory IPC
- Test with League (in custom games only!)

### Phase 3 (Variable)
- Contact Riot Developer Relations
- Get approval/rejection
- If approved: full implementation
- If rejected: stick with borderless windowed

---

## Risks

### High Risk ⚠️
- **Vanguard ban**: DLL injection will be detected
- **Account suspension**: Possible permanent ban
- **Legal issues**: ToS violation

### Medium Risk ⚠️
- **Game crashes**: DirectX hooking is fragile
- **Patch breaks**: Every League patch may break the hook
- **Performance**: Overlay adds rendering overhead

### Low Risk ✅
- **Borderless windowed**: Safe, Vanguard-approved
- **No injection**: Uses standard APIs only

---

## Decision Point

**Do you want me to:**

1. **Contact Riot first** (RECOMMENDED)
   - Email Developer Relations
   - Ask about overlay permissions
   - Wait for response

2. **Implement DirectX injection NOW** (RISKY)
   - Full implementation
   - Test at your own risk
   - Possible account ban

3. **Stick with borderless windowed** (SAFE)
   - Already implemented
   - Works today
   - No ban risk
   - Just needs UI integration

**Which approach should I take?**
