# Your first configured project

Build a browser page with one feature, then ask Poly to check what would be required to ship the same feature on Linux. You need the installed `poly` CLI. The shell snippets use macOS or Linux syntax. On Windows, create the same directories and files in your editor.

## 1. Create the feature

In a directory where you keep projects, run:

```sh
mkdir -p reading-list/Books.poly
cd reading-list
```

Create `Books.poly/module.json`:

```json
{"requires": []}
```

Create `Books.poly/web.html`:

```html
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>Reading list</title>
<h1>Reading list</h1>
<ul><li>World Atlas</li></ul>
</html>
```

The feature needs no storage or network service yet. Its empty requirements list is sufficient.

## 2. Describe the application

Create `poly.json` next to the `Books.poly` directory:

```json
{
  "version": 1,
  "modules": { "books": "Books.poly" },
  "adapters": {},
  "profiles": {
    "reader": {
      "target": "web",
      "host": "browser",
      "entries": ["books"],
      "bindings": {}
    }
  }
}
```

Here `reader` is a profile name you choose. The `modules` line is optional: without it Poly uses every `*.poly` next to `poly.json` and names `Books.poly` `books`. This tutorial keeps it because step 4 adds more `.poly` copies of the same feature. The target `web` tells Poly which member to look for. The host `browser` tells it where this profile's services must be usable.

```sh
poly check
poly eject poly.json site
```

Expect `OK poly.json (1 profiles; reader: 1 entry)`. Open `site/reader/books.html` in a browser to see the list. This static page is ready after ejection. For an app that needs compilation, add a build command to its profile. The [catalog manifest](../examples/catalog/poly.json) shows a working example.

## 3. See target validation in action

Add the following second property inside `profiles`, with a comma after the existing `reader` object:

```json
"linux": {
  "target": "linux",
  "host": "desktop",
  "entries": ["books"],
  "bindings": {}
}
```

Run `poly check`. You should get `poly: linux -> books: missing linux.rs`. This is an obligation created by listing Books in the Linux profile. If Linux is part of your product, supply its view in `Books.poly/linux.rs` and configure the native build to compile it. If your app is browser-only, remove the Linux profile. A successful check establishes source coverage. The native compiler still has to build the view.

## 4. Change how the feature is stored

With the browser-only manifest restored, run:

```sh
poly collapse Books.poly Books-packed.poly
poly read Books-packed.poly web.html
```

Change the manifest's `modules.books` path to `Books-packed.poly`, run `poly check`, then `poly eject poly.json site-packed`. The emitted HTML is identical. To return to editor-friendly files, use `poly expand Books-packed.poly Books-expanded.poly` and point the manifest at that directory. Conversion always writes a new destination, so choose one representation as the project's source of truth.

For a feature that saves changes, follow the same steps with a named service requirement, a binding for each profile that exposes the feature, and host code implementing the service. [Designing hosts and adapters](adapters.md).
