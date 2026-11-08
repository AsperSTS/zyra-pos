//! Sensor biométrico del teléfono (huella o rostro). El sistema operativo valida; la app nunca ve ni guarda
//! la huella (R61). Es una interfaz para poder probar la lógica con un sensor falso en cualquier equipo.

/// Por qué no se verificó la identidad. Cancelar NO es un fallo del sensor: no cuenta para el bloqueo (R59).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SensorError {
    /// El usuario tocó "Usar PIN" o cerró la pantalla.
    Cancelado,
    /// El sensor no reconoció a la persona, o no está disponible en ese momento.
    Fallido(String),
}

/// Lo que la app necesita de un sensor.
pub trait Sensor: Send + Sync {
    /// ¿Hay un sensor con huella o rostro dados de alta en el sistema?
    fn disponible(&self) -> bool;
    /// Qué hardware es, para decirlo en pantalla: "faceId", "touchId" o "ninguno".
    fn tipo(&self) -> &'static str {
        "ninguno"
    }
    /// Pide al usuario que se identifique. `Ok` solo si el sistema operativo lo aceptó.
    fn verificar(&self, motivo: &str) -> Result<(), SensorError>;
}

/// Escritorio: en el Piloto no hay huella en la PC (Windows Hello queda para la versión comercial).
pub struct SinSensor;

impl Sensor for SinSensor {
    fn disponible(&self) -> bool {
        false
    }

    fn verificar(&self, _motivo: &str) -> Result<(), SensorError> {
        Err(SensorError::Fallido(
            "Este equipo no tiene huella disponible. Use su PIN.".to_string(),
        ))
    }
}

/// Teléfono: usa el plugin oficial de Tauri, que llama a BiometricPrompt (Android) o LocalAuthentication (iOS).
#[cfg(mobile)]
pub struct SensorMovil {
    pub app: tauri::AppHandle,
}

#[cfg(mobile)]
impl SensorMovil {
    fn estado(&self) -> Option<tauri_plugin_biometric::Status> {
        use tauri_plugin_biometric::BiometricExt;
        self.app.biometric().status().ok()
    }
}

#[cfg(mobile)]
impl Sensor for SensorMovil {
    fn disponible(&self) -> bool {
        self.estado().is_some_and(|s| s.is_available)
    }

    fn tipo(&self) -> &'static str {
        use tauri_plugin_biometric::BiometryType;
        match self.estado().map(|s| s.biometry_type) {
            Some(BiometryType::FaceID) => "faceId",
            Some(BiometryType::TouchID) => "touchId",
            _ => "ninguno",
        }
    }

    fn verificar(&self, motivo: &str) -> Result<(), SensorError> {
        use tauri::plugin::mobile::PluginInvokeError;
        use tauri_plugin_biometric::{AuthOptions, BiometricExt, Error};
        let opciones = AuthOptions {
            // Solo biometría: el PIN del sistema no reemplaza a la huella (R61).
            allow_device_credential: false,
            cancel_title: Some("Usar PIN".to_string()),
            title: Some("Zyra".to_string()),
            subtitle: Some(motivo.to_string()),
            confirmation_required: Some(false),
            ..AuthOptions::default()
        };
        self.app
            .biometric()
            .authenticate(motivo.to_string(), opciones)
            .map_err(|e| match e {
                // Códigos que el plugin devuelve cuando la persona cancela (iOS y Android).
                Error::PluginInvoke(PluginInvokeError::InvokeRejected(r))
                    if matches!(
                        r.code.as_deref(),
                        Some("userCancel" | "appCancel" | "systemCancel")
                    ) =>
                {
                    SensorError::Cancelado
                }
                otro => SensorError::Fallido(otro.to_string()),
            })
    }
}
