# With Skylight

[Skylight](https://github.com/COPPSARY/skylight) is an island for the top of your screen. Skylight Control looks after
the laptop. Each works without the other.

| | On its own | With Skylight |
|---|---|---|
| Card with mode, temperatures, fans and battery | | One swipe away on the island, with buttons to change the mode |
| Message after a key press | A pill at the top of the screen | In the island itself |

The card needs Skylight 0.8.6 or newer. Messages in the island need Skylight Control 0.2.1 and a version of Skylight
after 0.8.6 that takes them. Until then they show as a pill below the island.

## Connect them

1. In Skylight Control, open Details, Settings, and turn on **Show in Skylight**.
2. In the settings of Skylight, under Plugins, switch Skylight Control on.

## How it works

The first step writes a folder named `skylight-control` into Skylight's plugin folder. In it are a logo and a
`plugin.json` that names one command, `skylight-control card`. Skylight runs it every ten seconds, and it prints
what the card shows. A button on the card runs the same command again with what to do. Messages go to
Skylight as they happen, over the pipe `\\.\pipe\skylight`. If it does not answer within 40 milliseconds, the pill
shows instead. Everything stays on your computer. Turning the switch off removes the folder.
