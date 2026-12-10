<div align="center">

<img src="assets/zenth-logo.png" alt="Zenth Logo" width="128" height="128" />

# ✦ ZENTH ✦

### **Tu escritorio vivo. Potente, cristalino y con 0% de desperdicio.**

*Fondos animados a 60 FPS · Widgets interactivos estilo Linux · Barra de tareas estilo cristal · Organizador universal de archivos · Utilidades Pro*

<br/>

[![Version](https://img.shields.io/badge/Versión-v1.2.0-00d2ff?style=for-the-badge&logo=semanticrelease&logoColor=white)](https://github.com/wareon711/Zenth/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=for-the-badge&logo=windows11&logoColor=white)](https://github.com/wareon711/Zenth)
[![Built with Rust](https://img.shields.io/badge/Rust-100%25%20Nativo-f74c00?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Direct3D 11](https://img.shields.io/badge/Motor-Direct3D%2011%20%2B%20Direct2D-7b2cbf?style=for-the-badge&logo=nvidia&logoColor=white)](https://github.com/wareon711/Zenth)
[![Zero Dependencies](https://img.shields.io/badge/Peso-~1.17%20MB%20Portable-10b981?style=for-the-badge&logo=checkmarx&logoColor=white)](https://github.com/wareon711/Zenth/releases/latest)
[![CPU Idle](https://img.shields.io/badge/CPU%20en%20Pausa-0.00%25-ff2d55?style=for-the-badge&logo=speedtest&logoColor=white)](#%E2%9A%A1-rendimiento-extremo)

<br/>

[⬇️ **Descargar Instalador (`ZenthSetup.exe`)**](https://github.com/wareon711/Zenth/releases/latest) · [📦 **Versión Portable (`zenth.exe`)**](https://github.com/wareon711/Zenth/releases/latest) · [✨ **Características**](#-todo-lo-que-incluye-zenth) · [🛠️ **Compilar desde código**](#-compilar-desde-el-código-fuente)

</div>

---

## 🌟 ¿Por qué **Zenth**?

**Zenth** nace para reemplazar aplicaciones pesadas que consumen cientos de MB de RAM y drenan tu batería. Todo está escrito desde cero en **Rust nativo**, usando **Direct3D 11**, **Media Foundation**, **Direct2D** y **Win32/WinRT** puro, en **un solo archivo de ~1.17 MB** y sin dependencias externas.

> 💡 **Interfaz Apple Glass (Claro / Oscuro Automático):** Detecta automáticamente si Windows está en modo Claro u Oscuro y aplica un diseño translúcido con respuesta instantánea en milisegundos.

---

## ✨ Todo lo que incluye Zenth

<table>
<tr>
<td width="50%" valign="top">

### 🎬 Fondos Animados Ultra-Fluid (60 FPS)
- **Motor Nativo Direct3D 11 + Media Foundation:** Decodificación por hardware (iGPU / GPU) + fallback WARP universal.
- **Loop sin cortes (Gapless Crossfade):** Doble motor sincronizado con shader HLSL `lerp` para transiciones invisibles.
- **Workshop Integrado:** Explora, previsualiza y descarga miles de fondos animados directamente desde la app.
- **Consumo 0% Inteligente:** Se pausa automáticamente cuando una ventana tapa el escritorio, bloqueas sesión o apagas la pantalla.
- **Recuperación Inmortal:** Se re-engancha solo tras suspender, reiniciar Explorer o cambiar de monitor.

</td>
<td width="50%" valign="top">

### 🧩 Widgets de Escritorio Estilo Linux
Cada uno de los **8 widgets** es **100% independiente** (su propia posición, color, opacidad, tarjeta, fuente y tamaño `50%–250%`):
- 🎵 **Reproductor de Música Interactivo:** Carátula del álbum en vivo, título, artista, controles (`⏮ ▶/⏸ ⏭`) y **barra de progreso adelantable** sincronizada con **Spotify, YouTube, Edge, Chrome, Apple Music y VLC**.
- 🕒 **Reloj & Fecha** (`12h/24h`, segundos opcionales, 5 tipografías).
- 👋 **Saludo Personalizado** según la hora del día.
- 📊 **Monitor CPU, RAM y Batería** con barras en tiempo real.
- 💾 **Disco C:** · 🌐 **Velocidad de Red (↓/↑)** · ⏱️ **Uptime** · 📅 **Calendario Mensual**.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 🪟 Barra de Tareas Cristal Pro
Inspirada en **TranslucentTB** + **Lucent**, con aplicación en milisegundos:
- **5 Modos:** `Normal`, `Transparente`, `Desenfoque` (blur gaussiano `1–25 px`), `Acrílico` y `Sólido`.
- **Presets con 1 clic:** *Transparente puro*, *Obsidiana*, *Cristal claro*, *Desenfoque azul*, *Neón cristal*.
- **Personalización Total:** Color de tinte, opacidad (`5%–100%`), borde superior, alineación de iconos Win11 (`Izquierda / Centro`), **Auto-ocultar**, **Acrílico automático al maximizar**, botón de **Búsqueda**, **Vista de tareas**, **Widgets de Windows** y **Segundos en el reloj**.

</td>
<td width="50%" valign="top">

### 🗂️ Organizador Universal de Archivos
Ordena carpetas caóticas en milisegundos sin depender de Python ni scripts externos:
- **31 Categorías Multi-Carrera + Fallback Universal:** PDF, Word, Excel, PowerPoint, Imágenes (`JPG/PNG/AVIF/HEIC/RAW`), Audio (`MP3/FLAC/OPUS`), Videos, 3D/CAD/Arquitectura, Diseño (`PSD/FIG/AI`), Edición, Medicina (`DICOM`), Finanzas, Ciencia/Datos (`IPYNB/PARQUET`), Código (`40+` lenguajes), Comprimidos, Instaladores, Juegos/ROMs y más.
- **Reglas Personalizadas con Prioridad:** Ej. `pdf,docx => Escuela; psd,fig => Clientes`.
- **Simular + Deshacer:** Previsualiza antes de mover y revierte en 1 clic.
- **Auto-organizar Descargas** cada 30 s + **Clic derecho en Windows** (*"Organizar archivos con Zenth"*).

</td>
</tr>
</table>

### 🎨 Apariencia profunda para Windows
- **Perfiles de escritorio** Breeze, Nord, Lavanda, Ámbar y Menta, con paletas claras u oscuras, fondos de color, cristal y barra coordinada.
- **Color de acento personalizado** aplicado a Zenth, su barra y los colores de acento de Windows.
- **Modo claro/oscuro independiente** para Windows y aplicaciones, más control de transparencia.
- **Reversión:** Zenth guarda los valores de usuario anteriores y permite restaurarlos sin permisos de administrador.

---

## ⚡ Utilidades del Sistema & Auto-Actualizaciones

<div align="center">

| Herramienta | Qué hace |
| :--- | :--- |
| ☕ **Modo Cafeína** | Mantiene la PC y la pantalla despiertas mientras descargas o trabajas |
| 👁️ **Modo Enfoque** | Oculta o vuelve a mostrar todos los iconos del escritorio con 1 clic |
| 🧹 **Limpiador `%TEMP%`** | Elimina archivos temporales acumulados y muestra los MB liberados |
| 🗑️ **Vaciar Papelera** | Libera espacio al instante sin confirmaciones |
| 🚀 **Optimizar RAM** | Compacta el Working Set de Zenth al mínimo |
| 🔄 **Reiniciar Explorer** | Refresca la barra de tareas y el escritorio si algo se traba |
| 🔔 **Auto-Updater Nativo** | Revisa `wareon711/Zenth` al iniciar y muestra ventana **Actualizar / Cancelar** sin borrar tus fondos ni ajustes |

</div>

---

## 🚀 Instalación rápida (Para compartir con amigos)

1. Descarga **`ZenthSetup.exe`** desde [**Releases**](https://github.com/wareon711/Zenth/releases/latest).
2. Ejecútalo (**no pide permisos de administrador**).
3. Se instalará automáticamente en `%LOCALAPPDATA%\Zenth`, creará tus accesos directos en **Escritorio** y **Menú Inicio**, activará el inicio automático en segundo plano y abrirá el panel.

> Si Windows SmartScreen muestra aviso por ser un ejecutable independiente sin firma comercial, haz clic en **Más información → Ejecutar de todas formas**.

---

## 🛠️ Compilar desde el código fuente

Requisitos: **Windows 10/11 x64**, **Rust (MSVC)** y **Windows SDK (`rc.exe`)**.

```powershell
git clone https://github.com/wareon711/Zenth.git
cd Zenth
cargo build --release
```

El binario optimizado se generará en `target/release/zenth.exe` con perfil de tamaño mínimo (`opt-level = "z"`, LTO completo y símbolos eliminados).

---

<div align="center">

### Hecho con ❤️ en **Rust** · [**wareon711/Zenth**](https://github.com/wareon711/Zenth)

</div>
