# Ledge downloads

Sends the progress of browser downloads to Ledge, and pauses, resumes or cancels one when Ledge asks. It needs two
permissions, `downloads` and `nativeMessaging`, and talks to nothing but Ledge on this computer. It polls once a second
while something downloads, and until the downloads paused meanwhile are resumed or cancelled.

After an update of this folder, press the reload button of the extension: an old copy does not answer orders.

## Install

- Chrome: open `chrome://extensions`, turn on "Developer mode", choose "Load unpacked" and pick this folder.
- Edge: the same from `edge://extensions`.
- Firefox 121 or later: open `about:debugging#/runtime/this-firefox`, choose "Load Temporary Add-on" and pick
  `manifest.json`. Firefox removes it when it closes; a permanent install needs a copy signed by Mozilla.

The `key` in `manifest.json` gives the extension the same id in every Chrome and Edge:
`ikeimndipibnlakehlglfpnimabdclem`. In Firefox the id is `downloads@ledge.local`.

## Native host

The browser starts Ledge through a manifest file named `com.ledge.downloads.json`. For Chrome and Edge:

```json
{
  "name": "com.ledge.downloads",
  "description": "Ledge",
  "path": "C:\\path\\to\\ledge-browser-host.cmd",
  "type": "stdio",
  "allowed_origins": ["chrome-extension://ikeimndipibnlakehlglfpnimabdclem/"]
}
```

Firefox needs its own file, with this line in place of `allowed_origins`:

```json
"allowed_extensions": ["downloads@ledge.local"]
```

A manifest cannot hold arguments, so `path` names a small command file:

```bat
@"C:\path\to\ledge.exe" --browser-host
```

The default value of one registry key per browser holds the full path of the manifest:

| Browser | Key |
|---|---|
| Chrome | `HKCU\Software\Google\Chrome\NativeMessagingHosts\com.ledge.downloads` |
| Edge | `HKCU\Software\Microsoft\Edge\NativeMessagingHosts\com.ledge.downloads` |
| Firefox | `HKCU\Software\Mozilla\NativeMessagingHosts\com.ledge.downloads` |

## Messages

Each message is a 32-bit little-endian length followed by JSON:

```json
{
  "type": "downloads",
  "items": [
    { "id": "7", "name": "file.zip", "received": 500, "total": 1000, "speed": 800, "state": "downloading" }
  ]
}
```

`total` is `null` when unknown, `speed` is in bytes per second, and `state` is `downloading`, `paused`, `completed` or
`failed`. A download that ends is sent once more with its final state.

Ledge sends orders, `pause`, `resume` or `cancel`, about one download of the last list:

```json
{ "type": "order", "order": "pause", "id": "7" }
```

The extension ignores any other message. It answers each order; `accepted` is `false` when the browser refuses, or when
the last list does not have this download:

```json
{ "type": "answer", "order": "pause", "id": "7", "accepted": true }
```

## Tests

`node --test extension/` from the root of the repository. Node starts the folder through `main` in `package.json`.
