# Tema «Text» clásico de Spicetify para Rustify

Adaptación para **Rustify 0.1.8** del tema [Text de Spicetify](https://github.com/spicetify/spicetify-themes/tree/master/text) (variante clásica **Spotify** con carátulas visibles).

## Qué añade este fork

- **Selector de modo visual en CSS (`--rustify-layout: text`)**: permite alternar en caliente entre el diseño original (`default`, ausente o valor desconocido) y la composición plana monoespaciada (`text`) desde `custom.css`.
- **Tipografía monoespaciada consistente**: prioriza `JetBrains Mono` con alternativa monoespaciada del sistema (`Cascadia Mono`, `Consolas`, etc.) compartida entre medición y renderizado, preservando los iconos vectoriales.
- **Marcos rotulados de 1 px**: separación independiente de `Páginas`, `Biblioteca`, `Principal` y `Reproduciendo` (en el idioma activo de Rustify), con títulos que interrumpen el borde superior y resaltado verde `#1ed760` en foco/hover.
- **Inicio con banner ASCII y portadas cuadradas**: cabecera ASCII verde `Rustify`, filtros rectangulares y estanterías de portadas cuadradas `0px` con título y artista debajo.
- **Reproductor inferior opaco y enmarcado**: carátula `36x36`, controles de transporte centrados, barra de volumen verde discontinua y barra de progreso verde con contador `transcurrido / -restante`.
- **Navegación completa y overlays adaptados**: listas de pistas compactas priorizando título, artista y duración; vistas de búsqueda, biblioteca, álbum, artista, playlist, cola, letra, créditos, menús y ajustes sin cápsulas translúcidas.
- **Perfil aislado de pruebas**: soporte de `RUSTIFY_DATA_DIR` (aísla datos y el mutex de instancia única en Windows) y `RUSTIFY_WINDOW_SIZE`.

## Activación y vuelta atrás

1. Habilita **Custom CSS (hot-reload)** en **Ajustes → Apariencia**.
2. Copia [`themes/text-classic.css`](text-classic.css) en `%LOCALAPPDATA%\rustify\custom.css`.
3. Para volver a la apariencia original en caliente, cambia `--rustify-layout: text;` por `--rustify-layout: default;` (o elimina la propiedad).

## Variables admitidas en modo Text

| Variable | Valor por defecto | Uso |
|---|---|---|
| `--rustify-layout` | `default` | `text` activa la composición Text; `default` o cualquier otro valor usa el diseño original. |
| `--bg-color` | `#121212` | Fondo uniforme de ventana y paneles. |
| `--text-color` | `#ffffff` | Texto principal. |
| `--muted-color` | `#b3b3b3` | Texto secundario e iconos inactivos. |
| `--accent` | `#1db954` | Acento principal y barra de volumen. |
| `--accent-active` | `#1ed760` | Estados activos, pista actual y progreso. |
| `--banner` | `#1ed760` | Color del banner ASCII y cabeceras principales. |
| `--border-inactive` | `#535353` | Borde de 1 px en reposo. |
| `--border-active` | `#1ed760` | Borde activo en hover/foco y overlays. |
| `--header-color` | `#535353` | Color de los títulos sobre el borde de cada marco. |
| `--highlight` | `#1a1a1a` | Fondo de filas activas o bajo cursor. |

## Capturas comparativas

![Comparación entre Spicetify Text y el fork de Rustify](../docs/screenshots/text-theme/comparison-sheet.png)

- Inicio antes (`default`): [`home-before-default.png`](../docs/screenshots/text-theme/home-before-default.png)
- Inicio después (`text`): [`home-after-text.png`](../docs/screenshots/text-theme/home-after-text.png)
- Ventana estrecha (`840x620`): [`narrow-window-text.png`](../docs/screenshots/text-theme/narrow-window-text.png)
- Playlist con pista activa: [`playlist-active-text.png`](../docs/screenshots/text-theme/playlist-active-text.png)
- Búsqueda, cola y ajustes: [`search-text.png`](../docs/screenshots/text-theme/search-text.png) · [`queue-drawer-text.png`](../docs/screenshots/text-theme/queue-drawer-text.png) · [`settings-text.png`](../docs/screenshots/text-theme/settings-text.png)
