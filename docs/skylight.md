# With Skylight

[Skylight](https://github.com/COPPSARY/skylight) is an island for the top of your screen. Skylight Control looks after
the laptop. Each works without the other.

| | On its own | With Skylight |
|---|---|---|
| Card with mode, temperatures, fans and battery | | One swipe away on the island, with buttons to change the mode |
| Message after a key press | A pill at the top of the screen | In the island itself |

The card needs Skylight 0.8.6 or newer. Messages in the island need Skylight 0.8.7 and Skylight
Control 0.2.1, or newer. With older versions they show as a pill below the island.

## Connect them

In the settings of Skylight, under Plugins, switch Skylight Control on. That is all: when Skylight is there,
Skylight Control adds itself the first time it starts. Skylight asks you before it runs any plugin.

To take it out, open Details, Settings in Skylight Control and turn off **Show in Skylight**. It stays off.

## How it works

Skylight Control writes a folder named `skylight-control` into Skylight's plugin folder. In it are a logo and a
`plugin.json` that names one command, `skylight-control card`. Skylight runs it every ten seconds, and it prints
what the card shows. A button on the card runs the same command again with what to do. Messages go to
Skylight as they happen, over the pipe `\\.\pipe\skylight`. If it does not answer within 40 milliseconds, the pill
shows instead. Everything stays on your computer. Turning the switch off removes the folder.
