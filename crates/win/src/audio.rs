//! F20: per-application volume through the Windows audio session API, the
//! same setting as the per-app sliders in the Windows Volume Mixer. Nothing
//! is sent to the client and its process is never opened: Windows reports
//! which process owns each audio session.

use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::Interface;

/// Access to the audio sessions of every active playback device.
#[derive(Debug)]
pub struct AudioSessions {
    devices: IMMDeviceEnumerator,
}

/// One application's audio session on one playback device.
#[derive(Debug)]
pub struct AudioSession {
    pid: u32,
    volume: ISimpleAudioVolume,
}

impl AudioSessions {
    /// Call on the UI thread. Initialises COM for it (apartment threaded, as
    /// a thread with a message loop should be).
    pub fn new() -> crate::Result<Self> {
        // SAFETY: plain COM initialisation of the calling thread. S_FALSE
        // (already initialised the same way) is fine; a mode conflict is
        // returned as an error.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        // SAFETY: creating the system's device enumerator object.
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        Ok(AudioSessions { devices })
    }

    /// Every audio session on every active playback device right now.
    /// Devices or sessions that cannot be read are skipped.
    pub fn sessions(&self) -> Vec<AudioSession> {
        let mut out = Vec::new();
        // SAFETY: COM calls on interfaces we own; each returned interface is
        // reference counted by the windows crate and released on drop.
        unsafe {
            let Ok(list) = self
                .devices
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            else {
                return out;
            };
            let count = list.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(device) = list.Item(i) else { continue };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(sessions) = manager.GetSessionEnumerator() else {
                    continue;
                };
                for j in 0..sessions.GetCount().unwrap_or(0) {
                    let Ok(control) = sessions.GetSession(j) else {
                        continue;
                    };
                    let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    let Ok(pid) = control2.GetProcessId() else {
                        continue;
                    };
                    let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
                        continue;
                    };
                    out.push(AudioSession { pid, volume });
                }
            }
        }
        out
    }
}

impl AudioSession {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Current level, 0.0 to 1.0.
    pub fn volume(&self) -> Option<f32> {
        // SAFETY: read-only COM call on an interface we own.
        unsafe { self.volume.GetMasterVolume().ok() }
    }

    /// Set the level (clamped to 0.0..=1.0). Returns whether it worked.
    pub fn set_volume(&self, level: f32) -> bool {
        // SAFETY: COM call on an interface we own; a null event context is
        // documented as allowed.
        unsafe {
            self.volume
                .SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null())
                .is_ok()
        }
    }
}
