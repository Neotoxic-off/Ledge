# Ledge architecture

Ledge is a personal Windows 11 bar that replaces the taskbar, the Start menu and the notification banners.

| Crate | Role | `unsafe` |
|---|---|---|
| `ledge-core` | Pure logic: springs, calculator, dates, search ranking, tiling, stores | forbidden |
| `ledge-net` | IMAP, Discord RPC, lyrics, torrent and browser download sources, and the orders to pause, resume or cancel | forbidden |
| `ledge-phone` | KDE Connect protocol v8 | forbidden |
| `ledge-tls` | The cryptography shared by the two above | forbidden |
| `ledge-win` | Every Win32 and WinRT call, behind safe types | allowed |
| `ledge-hook` | Small DLL loaded into Explorer: folder menus and nothing else | allowed |
| `ledge` | State, views, application, guardian process | forbidden |

## Rules

- One UI thread owns the state, the windows and the drawing. Blocking work runs on `std::thread` workers that send
  results over `mpsc` channels. There is no async runtime.
- Every persistent change to Windows is journalled before it is made. The guardian process undoes it when Ledge dies or
  hangs; `ledge restore` and the next start do the same.
- Clocks, sockets and folders are injected, so tests never touch the user's data.

## Security requirements

1. Phone: the device ID before TLS, the one after TLS and the certificate CN are equal; the protocol version does not
   change; versions below 8 are refused. The exact certificate is pinned and the handshake signature is verified, on
   payload connections too. Pairing needs a click with the verification key shown.
2. Received files: base name only, reserved names and `:` refused, never overwritten, never opened automatically, size
   enforced, Mark-of-the-Web added.
3. Login codes: copied on click only, excluded from clipboard history and cloud sync, never logged or stored.
4. IMAP: implicit TLS on 993 with normal certificate checks and no way around them. Secrets live in Credential Manager.
   Outlook uses the OAuth 2 device code flow with the user's own application id and no client secret; access tokens stay in memory.
5. Mail, notification and phone text is untrusted: plain text, control and bidi characters removed, sizes capped.
   Only `http` and `https` links open, on click.
6. The keyboard hook never stores or logs keys. Ledge runs unelevated.
7. Discord uses the user's own application through OAuth; the token of the Discord client is never read.
8. Updates come only from the project's GitHub releases over HTTPS. The SHA-256 published by GitHub must match, an older
   version is never offered, and nothing is installed without a click.
