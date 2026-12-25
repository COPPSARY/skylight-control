# With Skylight

[Skylight](https://github.com/COPPSARY/skylight) is an island for the top of your screen. Skylight Control looks after
the laptop. Each works without the other.

| | On its own | With Skylight |
|---|---|---|
| Card with mode, temperatures, fans and battery | | One swipe away on the island, with buttons to change the mode |
| Message after a key press | A pill at the top of the screen | A pill below the island |

This needs a version of Skylight that has plugins.

## Connect them

1. In Skylight Control, open Details, Settings, and turn on **Show in Skylight**.
2. In the settings of Skylight, under Plugins, switch Skylight Control on.

## How it works

The first step writes a folder named `skylight-control` into Skylight's plugin folder. In it are a logo and a
`plugin.json` that names one command, `skylight-control card`. Skylight runs it every ten seconds, and it prints
what the card shows. A button on the card runs the same command again with what to do. Everything stays on your
computer. Turning the switch off removes the folder.
