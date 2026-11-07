//! Constructor de comandos binarios ESC/POS sin dependencias ni E/S (T7.3).

use crate::encoding::{encode_text, CodePage};

/// Alineación horizontal de texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Left,
    Center,
    Right,
}

/// Escala de texto (fuente A estándar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextSize {
    Normal,
    DoubleWidth,
    DoubleHeight,
    DoubleBoth,
}

/// Tipo de corte de papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutType {
    Full,
    Partial,
}

/// Pin de control para pulso de apertura de cajón de dinero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerPin {
    Pin2,
    Pin5,
}

/// Nivel de corrección de error para código QR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrErrorCorrection {
    L,
    M,
    Q,
    H,
}

/// Generador puro de secuencias binarias ESC/POS.
#[derive(Debug, Clone)]
pub struct EscPosBuilder {
    buffer: Vec<u8>,
    code_page: CodePage,
}

impl Default for EscPosBuilder {
    fn default() -> Self {
        Self::new(CodePage::Pc850)
    }
}

impl EscPosBuilder {
    /// Crea un nuevo constructor con la página de códigos indicada.
    pub fn new(code_page: CodePage) -> Self {
        let mut builder = Self {
            buffer: Vec::with_capacity(1024),
            code_page,
        };
        builder.init();
        if let Some(cmd) = code_page.select_command() {
            builder.raw(&cmd);
        }
        builder
    }

    /// Inicializa la impresora a su estado predeterminado (`ESC @`).
    pub fn init(&mut self) -> &mut Self {
        self.buffer.extend_from_slice(&[0x1B, 0x40]);
        self
    }

    /// Configura la alineación del texto (`ESC a n`).
    pub fn align(&mut self, alignment: Alignment) -> &mut Self {
        let n = match alignment {
            Alignment::Left => 0,
            Alignment::Center => 1,
            Alignment::Right => 2,
        };
        self.buffer.extend_from_slice(&[0x1B, 0x61, n]);
        self
    }

    /// Activa o desactiva texto en negrita (`ESC E n`).
    pub fn bold(&mut self, enabled: bool) -> &mut Self {
        self.buffer
            .extend_from_slice(&[0x1B, 0x45, if enabled { 1 } else { 0 }]);
        self
    }

    /// Activa o desactiva subrayado (`ESC - n`).
    pub fn underline(&mut self, enabled: bool) -> &mut Self {
        self.buffer
            .extend_from_slice(&[0x1B, 0x2D, if enabled { 1 } else { 0 }]);
        self
    }

    /// Activa o desactiva texto invertido en blanco sobre negro (`GS B n`).
    pub fn invert(&mut self, enabled: bool) -> &mut Self {
        self.buffer
            .extend_from_slice(&[0x1D, 0x42, if enabled { 1 } else { 0 }]);
        self
    }

    /// Configura el tamaño del texto (`GS ! n`).
    pub fn size(&mut self, size: TextSize) -> &mut Self {
        let n = match size {
            TextSize::Normal => 0x00,
            TextSize::DoubleHeight => 0x01,
            TextSize::DoubleWidth => 0x10,
            TextSize::DoubleBoth => 0x11,
        };
        self.buffer.extend_from_slice(&[0x1D, 0x21, n]);
        self
    }

    /// Añade texto plano codificado según la página activa.
    pub fn text(&mut self, text: &str) -> &mut Self {
        let encoded = encode_text(text, self.code_page);
        self.buffer.extend_from_slice(&encoded);
        self
    }

    /// Añade texto plano seguido de un salto de línea (`0x0A`).
    pub fn line(&mut self, text: &str) -> &mut Self {
        self.text(text);
        self.buffer.push(0x0A);
        self
    }

    /// Añade un avance de N líneas (`ESC d n`).
    pub fn feed(&mut self, lines: u8) -> &mut Self {
        if lines == 1 {
            self.buffer.push(0x0A);
        } else if lines > 1 {
            self.buffer.extend_from_slice(&[0x1B, 0x64, lines]);
        }
        self
    }

    /// Inserta bytes sin procesar directamente al búfer.
    pub fn raw(&mut self, bytes: &[u8]) -> &mut Self {
        self.buffer.extend_from_slice(bytes);
        self
    }

    /// Envía el pulso para abrir el cajón de dinero (`ESC p m t1 t2`).
    pub fn open_drawer(&mut self, pin: DrawerPin) -> &mut Self {
        let m = match pin {
            DrawerPin::Pin2 => 0,
            DrawerPin::Pin5 => 1,
        };
        // t1 = 25 (50ms on), t2 = 250 (500ms off)
        self.buffer.extend_from_slice(&[0x1B, 0x70, m, 25, 250]);
        self
    }

    /// Realiza corte de papel (`GS V m`).
    pub fn cut(&mut self, cut_type: CutType) -> &mut Self {
        match cut_type {
            CutType::Full => {
                self.buffer.extend_from_slice(&[0x1D, 0x56, 0x00]);
            }
            CutType::Partial => {
                // Corte parcial avanzando 3 líneas antes de cortar
                self.buffer.extend_from_slice(&[0x1D, 0x56, 0x41, 0x03]);
            }
        }
        self
    }

    /// Imprime un código QR nativo ESC/POS usando el comando GS ( k.
    pub fn qr_code(&mut self, data: &str, module_size: u8, ec: QrErrorCorrection) -> &mut Self {
        let payload = data.as_bytes();
        if payload.is_empty() {
            return self;
        }

        // 1. Seleccionar modelo 2 de QR
        self.buffer
            .extend_from_slice(&[0x1D, 0x28, 0x6B, 0x04, 0x00, 0x31, 0x41, 0x32, 0x00]);

        // 2. Tamaño del módulo (puntos por celda, 1-16)
        let size = module_size.clamp(1, 16);
        self.buffer
            .extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x43, size]);

        // 3. Nivel de corrección de error (L: 48, M: 49, Q: 50, H: 51)
        let ec_code = match ec {
            QrErrorCorrection::L => 48,
            QrErrorCorrection::M => 49,
            QrErrorCorrection::Q => 50,
            QrErrorCorrection::H => 51,
        };
        self.buffer
            .extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x45, ec_code]);

        // 4. Almacenar datos en memoria del símbolo
        let len = (payload.len() + 3) as u16;
        let pl = (len & 0xFF) as u8;
        let ph = ((len >> 8) & 0xFF) as u8;
        self.buffer
            .extend_from_slice(&[0x1D, 0x28, 0x6B, pl, ph, 0x31, 0x50, 0x30]);
        self.buffer.extend_from_slice(payload);

        // 5. Imprimir el símbolo almacenado
        self.buffer
            .extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x51, 0x30]);
        self
    }

    /// Retorna los bytes binarios generados.
    pub fn build(self) -> Vec<u8> {
        self.buffer
    }
}
