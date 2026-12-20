# brand

The Pappaya mark, "Prompt p": a lowercase "p" with a prompt chevron in its bowl, in one black, `#1B1B1F`, or in white for dark backgrounds.

## Rules for using the mark

1. Use these files as they are. Do not redraw, recolour, stretch, rotate, outline or add effects to the mark. There is no other logo.
2. The mark has two colours only: Pappaya black `#1B1B1F` on light backgrounds, and white `#FFFFFF` on dark ones. On a page that follows the reader's light or dark setting, switch between `Pappaya-Prompt-Transparent.svg` and `Pappaya-Prompt-White.svg` with `prefers-color-scheme`, as the root `README.md` does.
3. Keep clear space around the mark of at least a quarter of its height, and do not show it smaller than 16 pixels.
4. Write the name as **Pappaya**: a capital P and a double p. Pappaya and the logo are trademarks of Unified Open Intelligence. From the project's first public day, material about the project writes the name as Pappaya™, at least at its first prominent mention.
5. Make new sizes from the SVG files, never by scaling a PNG.

## Files

| File | What it is |
|---|---|
| `Pappaya-Prompt-Black.svg` | The mark in black on a white square. |
| `Pappaya-Prompt-Reversed.svg` | The mark in white on a black square. |
| `Pappaya-Prompt-Transparent.svg` | The mark in black with no background. |
| `Pappaya-Prompt-White.svg` | The mark in white with no background, for dark backgrounds. |
| `Pappaya-Favicon.svg` | The favicon, as SVG: black, or white when the browser is in dark mode. |
| `Pappaya-Favicon.ico` | The favicon, as ICO (16, 32 and 48 pixels) for browsers that need it. |
| `Pappaya-Favicon-16.png` | The favicon as a 16 by 16 PNG: `Pappaya-Prompt-Reversed.svg`, the white mark on the black square, which reads on light and dark browser bars. |
| `Pappaya-Favicon-32.png` | The same at 32 by 32. |
| `Pappaya-Apple-Touch-Icon.png` | The same at 180 by 180, the home-screen icon on Apple devices. |
| `Pappaya-Icon-192.png` | The same at 192 by 192, for the web app manifest. |
| `Pappaya-Icon-512.png` | The same at 512 by 512, for the web app manifest. |
| `Pappaya-Social-Preview.svg` | The social preview image's source: the white mark from `Pappaya-Prompt-White.svg`, the name in Helvetica Neue Bold and the words "A programming language in early development", on Pappaya black. |
| `Pappaya-Social-Preview.png` | That image rendered at 1280 by 640, for the repository's social preview setting and link previews. |

## Making the icons again

The PNG files are made from the SVG files with `rsvg-convert` (librsvg), from this folder:

```bash
for size in 16 32; do rsvg-convert -w $size -h $size Pappaya-Prompt-Reversed.svg -o Pappaya-Favicon-$size.png; done
```

```bash
rsvg-convert -w 180 -h 180 Pappaya-Prompt-Reversed.svg -o Pappaya-Apple-Touch-Icon.png
```

```bash
for size in 192 512; do rsvg-convert -w $size -h $size Pappaya-Prompt-Reversed.svg -o Pappaya-Icon-$size.png; done
```

```bash
rsvg-convert -w 1280 -h 640 Pappaya-Social-Preview.svg -o Pappaya-Social-Preview.png
```

The social preview needs Helvetica Neue installed; without it, `rsvg-convert` uses another sans-serif font and the name sets differently.
