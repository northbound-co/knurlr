# Knurlr

One-click part generators for [Plasticity](https://www.plasticity.xyz/). Pick your settings, spin the preview around, hit **Make**, and the part lands in your open document as a real solid.

## Running it

1. Use a Plasticity build with the MCP server (27.1 beta or later).
2. Turn on **Preferences > Network > MCP Server**.
3. `cargo run --release`

## Making your own generator

A generator is a folder inside `generators`:

```
generators/
  shared/            helpers any generator can use
  screw/
    generator.toml   its settings
    script.js        the code that makes it
```

- **`generator.toml`** lists the settings. A setting's `type` is `choice`, `number` or `switch`. `show_if` hides it until another setting has a certain value.
- **`script.js`** reads them from `settings` and returns the finished body. It runs in Plasticity's [scripting API](https://share.plasticity.xyz/scripting/api/), so everything is in meters.
- To stop with a message, `throw new Error("Too short")`.

The preview updates when you save a script, so you can keep both open side by side.

## License

[MIT](LICENSE). Have fun with it.
