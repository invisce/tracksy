# Visual reference and original artwork

- Approved composition: `studio-approved.png`, the continuous waveform version with the borderless `Local · FLAC · 96 kHz` tag. Generated with the built-in imagegen tool and refined with the user before implementation.
- Local preview asset: `../public/artwork/preview-covers.png` (1536 × 1024). Six original artworks in a three-column, two-row sheet. CSS selects each square without altering the bitmap. These only illustrate the fictional browser library; native imports use actual embedded covers or a neutral fallback.
- Working-browser screenshot: `studio-live.jpg`.
- Font: locally bundled Outfit Variable. Icons: Lucide's official Svelte package, imported through its individual icon exports.

## Final cover-sheet generation prompt

Built-in imagegen was used with the approved Studio mockup as a visual reference:

> Use case: product-mockup asset generation. The input image is a STYLE AND CONTENT REFERENCE for the album cover photography only, NOT an edit target UI. Generate a clean 3-column by 2-row rectangular sprite sheet of SIX DISTINCT ORIGINAL SQUARE PHOTOGRAPHIC ALBUM ARTWORKS to use as local assets in the Tracksy music player. Every cell is exactly square, edge to edge, no padding, no margins, no gaps, no borders, no rounded corners, no text, no UI elements. Overall aspect ratio 3:2, suggested 1536 by 1024 pixels. Precisely three equal columns and two equal rows.
>
> Top-left artwork: match the referenced main album cover's vivid flowing orange fabric suspended over a sunlit white stone ledge, deep blue Mediterranean sea and pale blue sky with distant mountains. Beautiful natural sunlight, editorial film photograph, fabric fills upper-left, ocean lower-right. This is the most important cover.
>
> Top-middle artwork: warm salmon-pink modernist architectural walls with angular shadows and palm-tree silhouettes beneath a saturated blue sky, matching the pink architecture small cover in reference.
>
> Top-right artwork: sunlit sparkling turquoise ocean viewed from just under water with golden rays entering near the surface, matching the golden water small cover in reference.
>
> Bottom-left artwork: a sculptural whitewashed coastal building, olive tree, pale blue sky, serene afternoon light.
>
> Bottom-middle artwork: close-up of a curling cyan ocean wave at sunrise, warm orange horizon, original surf photography.
>
> Bottom-right artwork: muted coral/pink dusk clouds, small pale moon high above a blue sea, original quiet atmospheric photograph.
>
> Make these six separate finished photographic covers, rich and mature, tactile natural film grain, with the palette and quality in the reference. No artist faces, no real album covers, no logos, no writing, no typography. No interface, no tilted frames, no circles. Full-bleed rectangular 3x2 sheet only.
