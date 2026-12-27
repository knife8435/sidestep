# Import a pet

Drop a file or folder on Sidestep’s settings window, or choose **Import**. Sidestep copies the manifest and referenced images into a local ZIP and leaves your originals in place.

## Quick imports

- An animated GIF or WebP becomes a looping `idle` animation.
- A folder of PNG frames plays in natural filename order, so `frame2.png` precedes `frame10.png`. For multiple states, use subfolders such as `idle/`, `flee/` and `working/`.
- A standard Codex/Petdex PNG or still WebP sheet uses an 8 × 9 or 8 × 11 grid. Sidestep reads the first nine rows.

## Import from Petdex

1. Choose **Browse Petdex** and open a pet in the [gallery](https://petdex.dev/).
2. Copy the pet page address, such as `https://petdex.dev/pets/boba`.
3. In Sidestep, choose **Import → Paste Petdex link**. Check the pet name in the confirmation and choose **Yes** to download, validate and select the pet.

Sidestep reads clipboard text only when you choose that command. It recognizes HTTPS pet pages under `/pets/` and `/zh/pets/` on `petdex.dev`. It ignores query strings and fragments. Only after confirmation does it fetch the [public catalog](https://assets.petdex.dev/manifests/petdex-v1.json) and a matching ZIP from `assets.petdex.dev`. Direct download links and redirects are rejected.

The usual pack limits apply. Sidestep keeps a local copy of the manifest and referenced artwork. You can use it offline. If a link is unavailable or the catalog changes, download a compatible ZIP yourself and choose **Import → Choose a file**. Respect the creator’s terms for each pet.

## Custom packs

Put a UTF-8 `pet.json` beside the images. Import that file, its folder, or a ZIP or `.pet` containing the folder. Only `idle` needs visible frames. Omit states you do not have.

```json
{
  "displayName": "Fern",
  "states": {
    "idle": { "folder": "rest", "fps": 6 },
    "flee": ["run/1.png", "run/2.png", "run/3.png"],
    "thinking": "think.webp",
    "working": { "sheet": "type.png", "frames": 4, "fps": 10 },
    "needs_approval": "question.png",
    "interrupted": "pause.gif",
    "error": "oops.png",
    "done": "jump.gif"
  }
}
```

- Keep paths relative to the manifest. A frame list preserves its written order. Use `{"files":["a.png","b.png"],"fps":8}` to set its speed.
- For a shared sheet, set `"spritesheetPath":"poses.png"` and `"frameSize":[64,64]` at the top level. Use `{"row":1,"startFrame":2,"frames":4}` for a strip of four cells starting in the third column of the second row.
- GIF and animated WebP retain individual delays. PNG sequences and strips default to 9 fps. A state’s `frameDuration` in milliseconds overrides `fps`, which may also be set globally. Frame delays are limited to 33–2,000 ms.
- Directional `left` and `right` clips take precedence over `flee`. A single direction is mirrored. Missing states fall back to compatible clips, then `idle`. CodePets `pack.json` and the `animations`, `review`, `waiting` and `failed` aliases remain supported.

Use up to 48 cells per strip and 160 frames per pet, including mirrored frames. The limits are 128 KiB per manifest, 32 MiB per image and 64 MiB per pack. Keep the decoded sources under 32 million pixels in total and the display frames under 24 million. If a large pack exceeds the display limit, reduce the pet size or trim the animation.
