//! Glas-Effekt des Fensters unter Windows (Einstellung „Glass panels“).
//!
//! Unter Linux macht das der Compositor (KWin, Hyprland, picom …), dort ist hier nichts zu tun.

/// Welcher Windows-Effekt hinter das durchsichtige Fenster gelegt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glass {
    /// Acrylic über den Systemhintergrund (Windows 11 ab Build 22523): flüssig, auch beim Verschieben.
    Acrylic,
    /// Einfacher Weichzeichner (Windows 10 und frühe Windows-11-Versionen); Acrylic ruckelt dort
    /// beim Verschieben und Ändern der Größe.
    Blur,
}

/// Der Effekt für eine Windows-Build-Nummer.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn effect_for(build: u32) -> Glass {
    if build >= 22523 { Glass::Acrylic } else { Glass::Blur }
}

/// Glas-Effekt ein- oder ausschalten. Unter Linux ohne Wirkung.
#[tauri::command]
pub fn set_glass(window: tauri::WebviewWindow, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use tauri::window::{Effect, EffectsBuilder};
        let effects = enabled.then(|| {
            let effect = match effect_for(windows_build()) {
                Glass::Acrylic => Effect::Acrylic,
                Glass::Blur => Effect::Blur,
            };
            EffectsBuilder::new().effect(effect).build()
        });
        window.set_effects(effects).map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = (window, enabled);
    Ok(())
}

/// Build-Nummer von Windows aus der Registry (`CurrentBuildNumber`), 0 wenn unbekannt.
#[cfg(windows)]
fn windows_build() -> u32 {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), wide("CurrentBuildNumber"));
    let mut buf = [0u16; 32];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: Schlüssel und Name sind nullterminiert; RegGetValueW schreibt höchstens `size` Bytes.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if rc != 0 {
        return 0;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n]).trim().parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_effect_choice() {
        assert_eq!(effect_for(19045), Glass::Blur); // Windows 10 22H2
        assert_eq!(effect_for(22000), Glass::Blur); // Windows 11 21H2
        assert_eq!(effect_for(22523), Glass::Acrylic);
        assert_eq!(effect_for(26100), Glass::Acrylic); // Windows 11 24H2
    }
}
