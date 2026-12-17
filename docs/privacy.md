# Privacy: what Dutchman Electronics sends over a network

Dutchman Electronics reads your board on your computer and writes the result to a folder. It does not upload a
board, a part list, or a package, and it sends no usage data.

## Network requests

The complete list. Everything not on it runs offline.

| When | What is requested | What is sent | How to turn it off |
|---|---|---|---|
| Reading a tscircuit board whose parts link a 3D model by URL (`model_obj_url`, `model_step_url`, `model_glb_url`, `model_gltf_url`, `model_stl_url`, `model_wrl_url`) | The model and its referenced OBJ material libraries glTF binary buffers, or referenced PNG/JPEG texture images at that `https` address, from whatever host the board names (usually `modelcdn.tscircuit.com` or `modules.easyeda.com`) | The address itself and a client name (`Dutchman-Electronics`). No cookies, no credentials, no board data. | `--no-downloads` on `read`, or `DUTCHMAN_NO_DOWNLOADS=1` in the environment. Dutchman's setting "Download 3D models linked from boards" passes `--no-downloads` when it is off. |

The rules for that download, all enforced in `crates/dutchman-electronics/src/download.rs`:

- `https` only, and a redirect to anything else is refused; at most 3 redirects, and no address that carries a user
  name or password;
- at most 50 MB for one model, and 30 seconds for all of it;
- a model is fetched once. It is kept in your cache folder (`dutchman/models` under the platform cache folder:
  `~/.cache` or `$XDG_CACHE_HOME` on Linux, `~/Library/Caches` on macOS, `%LOCALAPPDATA%` on Windows), in a file named
  by the SHA-256 of its address, and read from there afterward. Delete the folder to forget them;
- with downloads off, a model already in the cache is still used and nothing else is requested;
- STEP, OBJ, GLB, glTF, STL, and WRL resources are cached. Referenced MTL files and external glTF buffers use the same rules, including cache use with downloads off. Embedded glTF data URIs stay local. PNG/JPEG textures referenced by OBJ MTL, GLB/glTF or WRL ImageTexture use these same rules and byte budgets. Images embedded in GLB or data URIs stay local. WRL Inline and EXTERNPROTO references are never fetched and receive omission notes;
- when a model cannot be had (offline, refused, too big, an error), the part gets its generic body and a note says
  `model at <host> couldn't be downloaded`, with the reason.

Reading a `.tsx` entry file runs the `tsci` command you installed (see `docs/tscircuit.md`); whatever `tsci` itself
requests is its own, not ours.
