<p align="center">
  <img src="docs/img/hero.png" alt="juice: la batería de tus cascos y tu ratón, dentro de la barra de tareas de Windows 11" width="100%">
</p>

<p align="center">
  <a href="https://github.com/Diego-Mardomingo/juice/releases/latest"><img src="https://img.shields.io/github/v/release/Diego-Mardomingo/juice?style=flat-square&color=EF9F27&label=versi%C3%B3n" alt="Versión"></a>
  <img src="https://img.shields.io/badge/Windows-11-0078D4?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11">
  <img src="https://img.shields.io/badge/hecho_con-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Diego-Mardomingo/juice?style=flat-square&color=10B981&label=licencia" alt="Licencia MIT"></a>
  <img src="https://img.shields.io/github/downloads/Diego-Mardomingo/juice/total?style=flat-square&color=84CC16&label=descargas" alt="Descargas">
</p>

<p align="center">
  <b>Un <code>.exe</code> de medio mega que pinta la batería de tus dispositivos inalámbricos<br>
  dentro de la barra de tareas, a la izquierda del reloj. Sin ventanas, sin red, sin permisos de administrador.</b>
</p>

<p align="center">
  <a href="https://github.com/Diego-Mardomingo/juice/releases/latest/download/juice-setup.exe"><b>⬇ Descargar juice</b></a>
  &nbsp;·&nbsp;
  <a href="#instalación">Instalación</a>
  &nbsp;·&nbsp;
  <a href="#cómo-se-usa">Cómo se usa</a>
  &nbsp;·&nbsp;
  <a href="#compilar">Compilar</a>
</p>

---

## Así se ve

juice vive **dentro** de la barra de tareas, no en una ventana flotante. Sigue el tema claro u oscuro de la barra en vivo y se ve nítido a cualquier escala.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/img/barra-oscuro.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/img/barra-claro.png">
    <img src="docs/img/barra-oscuro.png" alt="El Widget de juice en la barra de tareas" width="462">
  </picture>
</p>

De izquierda a derecha:

- **Salida de audio**: por dónde suena ahora mismo, con una línea naranja que se llena con el volumen.
- **Ratón VXE** al 92 %, **JBL Quantum 360** al 58 %: cada dispositivo con su icono, su pila y su nivel. La pila cambia de color según la carga (esmeralda, lima, amarillo, ámbar, naranja, rojo); el número no, para no dar el cante.
- **1MORE SonoFlow**, atenuado: está apagado, pero está **fijado**, así que juice sigue enseñando su último nivel conocido.

## Lo que hace

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Una ficha al pasar el ratón</h3>
      <p>Nombre, nivel y, si está desconectado, hace cuánto se leyó.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/img/ficha-oscuro.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/img/ficha-claro.png">
        <img src="docs/img/ficha-oscuro.png" alt="Ficha de un dispositivo desconectado" width="296">
      </picture>
    </td>
    <td width="50%" valign="top">
      <h3>Todo con un clic</h3>
      <p>Fijar u ocultar cada dispositivo, refrescar, iniciar con Windows. Sin ventana de configuración.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/img/menu-oscuro.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/img/menu-claro.png">
        <img src="docs/img/menu-oscuro.png" alt="Menú de un dispositivo" width="308">
      </picture>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Cambia la salida de audio en dos clics</h3>
      <p>Volumen arriba, todas tus salidas debajo. Elige una y pasa a ser la predeterminada de Windows, también para las llamadas.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/img/desplegable-oscuro.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/img/desplegable-claro.png">
        <img src="docs/img/desplegable-oscuro.png" alt="Desplegable de salida de audio" width="372">
      </picture>
    </td>
    <td width="50%" valign="top">
      <h3>Silencio a la vista</h3>
      <p>Con el audio silenciado, la línea se vacía y el nombre se apaga.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/img/barra-silenciado-oscuro.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/img/barra-silenciado-claro.png">
        <img src="docs/img/barra-silenciado-oscuro.png" alt="Selector de audio silenciado" width="100%">
      </picture>
      <h3>Y si no hay nada, la jarra</h3>
      <p>Sin dispositivos ni audio que enseñar, juice deja solo su jarra para que sepas que sigue ahí.</p>
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/img/jarra-oscuro.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/img/jarra-claro.png">
        <img src="docs/img/jarra-oscuro.png" alt="La jarra de juice en la barra" width="64">
      </picture>
    </td>
  </tr>
</table>

## Dispositivos compatibles

| Dispositivo | Cómo lo lee juice |
|---|---|
| 🎧 **Cascos Bluetooth** (1MORE SonoFlow y cualquiera que dé su batería a Windows) | La misma batería que enseña Configuración de Windows. Aparecen solos al conectarlos. |
| 🖱️ **Ratón VXE** (receptor `373B:1085`) | Habla directamente con el receptor USB, con el protocolo del ratón. Si el ratón está apagado, desaparece. |
| 🎧 **JBL Quantum 360** (receptor USB `0ECB:2115`) | Lee el receptor sin escribir nada, así que convive con QuantumENGINE abierto. |
| 🎮 **Mando de Xbox** (y cualquier mando, ratón o teclado Bluetooth LE que dé su batería a Windows) | La misma batería que enseña Configuración de Windows. Aparece solo al encenderlo. |
| 🎮 **Mando de PS4** (DualShock 4, por cable, Bluetooth o el adaptador de Sony) | Lee los informes que el mando manda sin parar, y sabe si está cargando. Por Bluetooth le pide los informes completos, como hace Steam. |
| 🔊 **Salidas de audio** | Todas las de Windows: cascos, altavoces, monitores… con su volumen y silencio en vivo. |

¿Tienes otro dispositivo que no aparece? [Abre una petición](https://github.com/Diego-Mardomingo/juice/issues/new/choose) contando cuál es.

## Instalación

1. Descarga [`juice-setup.exe`](https://github.com/Diego-Mardomingo/juice/releases/latest/download/juice-setup.exe) de la [última versión](https://github.com/Diego-Mardomingo/juice/releases/latest).
2. Ábrelo. Se instala en un momento, sin preguntas ni permisos de administrador, y juice aparece en la barra.

Queda en el menú Inicio y en **Configuración ▸ Aplicaciones ▸ Aplicaciones instaladas**, y se inicia con Windows (se puede quitar desde su menú). Para actualizar, abre el instalador de la versión nueva: conserva tus preferencias.

> [!NOTE]
> El instalador no está firmado, así que la primera vez Windows SmartScreen avisará de que es una aplicación desconocida. Pulsa **Más información → Ejecutar de todas formas**. Si lo prefieres, puedes [compilarlo tú mismo](#compilar).

**Para desinstalarlo:** Configuración ▸ Aplicaciones ▸ Aplicaciones instaladas ▸ juice ▸ **Desinstalar**. Se lleva todo: el programa, el acceso directo, el inicio con Windows y sus datos de `%APPDATA%\juice\`.

## Cómo se usa

| Sobre… | Acción | Qué pasa |
|---|---|---|
| un dispositivo | pasar el ratón | Ficha con nombre y nivel |
| un dispositivo | clic izquierdo | Ficha con su historial de nivel |
| un dispositivo | clic derecho | Menú: *Fijar*, *Ocultar*, *Refrescar ahora*, *Ocultos*, *Opciones*, *Salir* |
| la salida de audio | clic izquierdo | Desplegable con el volumen y todas las salidas |
| la salida de audio | rueda del ratón | Volumen ±2 |
| la salida de audio | clic central | Silenciar o quitar el silencio |
| la salida de audio | clic derecho | Menú: *Ocultar la salida de audio* y lo general |
| la píldora «+N» | pasar el ratón o clic | Los dispositivos que no caben en la barra |

- **Fijar** un dispositivo lo mantiene visible (atenuado, con su último nivel) cuando lo apagas.
- **Ocultar** lo quita de la barra para siempre; se recupera en *Ocultos*, junto a las salidas de audio ocultas.
- Las salidas de audio que no usas se ocultan desde el desplegable con el ojo de cada fila.
- En **Opciones** eliges qué se ve en la barra (la salida de audio, su nombre, los porcentajes y los fijados desconectados) y si juice se inicia con Windows.
- Con el **ajuste automático** (encendido de serie), si el widget no cabe junto a las apps de la barra se compacta solo: primero quita los porcentajes, después los fijados desconectados, después el nombre de la salida y, si aún no cabe, recoge los últimos dispositivos en una píldora «+N». Cuando vuelve a haber sitio, lo devuelve todo.

## Privacidad

juice **no usa la red**, no instala servicios ni tareas y no manda nada a ningún sitio. Solo guarda dos archivos de texto en `%APPDATA%\juice\`: las preferencias y un registro pequeño de diagnóstico. Al desinstalarlo se borran. En reposo usa prácticamente 0 % de CPU y unos 7 MB de memoria.

## Compilar

Hace falta Windows 10/11 con [Rust](https://rustup.rs/) (toolchain `stable-x86_64-pc-windows-msvc`) y las Build Tools de Visual Studio.

```powershell
cargo build --release                      # target\release\juice.exe
cargo run --release --example empaquetar   # target\release\instalador\juice-setup.exe
cargo test --release                       # Núcleo, códecs VXE/JBL, instalador e instantáneas de dibujo
pwsh scripts/desplegar.ps1                 # todo lo anterior, y además ejecuta el instalador
```

Diagnóstico de cada fuente: `cargo run --example leer_bluetooth`, `leer_vxe`, `leer_jbl` y `leer_audio`. Las imágenes de este README salen de `cargo run --example capturas_readme` y `pwsh scripts/generar_hero.ps1`.

<details>
<summary><b>Cómo funciona por dentro</b></summary>

- **Rust + Win32 directo** con [`windows-rs`](https://github.com/microsoft/windows-rs), sin framework de interfaz ni runtime async. Un único binario de ~560 KB.
- **El instalador** es un `.exe` pequeño en Rust que lleva `juice.exe` pegado al final. Instala para el usuario actual (`%LOCALAPPDATA%\Programs\juice\`, entrada en `HKCU\…\Uninstall`, acceso directo del menú Inicio), sin administrador. La desinstalación la hace el propio `juice.exe --desinstalar`.
- **El Widget** es una ventana en capas reparentada dentro de `Shell_TrayWnd`, anclada a la izquierda de la bandeja. Se dibuja con Direct2D y DirectWrite a un bitmap con alfa por píxel, y se recoloca solo si cambia la resolución, la escala, la bandeja o se reinicia Explorer.
- **Ratón VXE**: protocolo de informes HID de 17 bytes, tomado del driver [`hid-pulsar`](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-pulsar.c) del kernel Linux.
- **JBL Quantum 360**: solo lectura de dos informes HID de característica del receptor.
- **Audio**: Core Audio con avisos en vivo; el cambio de salida predeterminada usa la interfaz no documentada `IPolicyConfig`, la misma que [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) y [SoundSwitch](https://github.com/Belphemur/SoundSwitch).
- **La lógica** (qué se ve, en qué orden, colores, textos, menús) es pura y está cubierta por tests; también hay tests de instantánea que comparan el dibujo con imágenes de referencia.

</details>

## Limitaciones

- Pensado para **Windows 11** y solo para la barra del **monitor principal**.
- Meterse dentro de la barra no es algo que Windows soporte oficialmente: una actualización de Windows podría romperlo.
- Los textos están en español.
- Algunas salidas de audio solo aceptan ser predeterminadas para comunicaciones (por ejemplo, el canal *Chat* de los JBL); juice no puede ponerlas como salida general.

## Licencia

[MIT](LICENSE) © 2026 Diego López Mardomingo
