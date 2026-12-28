# Knurlr

One-click part generators for [Plasticity](https://www.plasticity.xyz/). Pick your settings, spin the preview around, hit **Make**, and the part lands in your open document as a real solid.

![Knurlr showing an M3 socket head screw](https://raw.githubusercontent.com/northbound-co/knurlr/main/assets/screenshot.jpg)

- **Screw** makes metric screws from M2 to M12.
- **Slope** tilts a round face, like the top of a rim. One edge stays put, you say how far down or up the other one goes, and it tells you how to do the same thing by hand.
- **Threads** cuts threads into your own model. Select a round wall in Plasticity: pegs get bolt threads, holes get tapped.

## Getting it (Windows)

1. Use a Plasticity build with the MCP server (27.1 beta or later), and turn on **Preferences > Network > MCP Server**.
2. Download the zip from [Releases](https://github.com/northbound-co/knurlr/releases/latest) and unzip it.
3. Run `knurlr.exe`. Keep the `generators` folder next to it.

Knurlr isn't signed, so Windows may warn you the first time you open it.

Head and thread sizes follow the common metric standards, but measure one before you print a whole batch.

## Building it yourself

`cargo run --release`
## Making your own generator

A generator is a folder inside `generators`:

```
generators/
  shared/            helpers any generator can use
  screw/
    generator.toml   its settings
    script.js        the code that makes it
```

- **`generator.toml`** lists the settings. A setting's `type` is `choice`, `number` or `switch`. A number gets a slider, or a dropdown if you give it some `picks`. `show_if` hides it until another setting has a certain value.
- **`script.js`** reads them from `settings` and returns the finished body. It runs in Plasticity's [scripting API](https://share.plasticity.xyz/scripting/api/), so everything is in meters.
- `ask("Too short")` stops and says why, `wait("Click a wall")` stops until you've done something, and `tell("8 mm wall")` shows one next to the preview.
- To work on what's selected in Plasticity instead of making a new part, set `edits = true` in `generator.toml`, and `works_on` to what you click, like "round wall". `shared/walls.js` helps with round walls.

A number can start somewhere else and offer other picks for each unit: give the generator a `units` choice and the number an `in_units` table, like `slope` does.

The preview updates when you save a script, so you can keep both open side by side.

## License

[MIT](LICENSE). Have fun with it.
