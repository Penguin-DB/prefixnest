# Integrace s launchery

[English](launcher-integration.md) · [README](README.cs.md)

PrefixNest nemění instalace launcherů. Launcher přesto může spustit aplikaci
spravovanou PrefixNestem tak, že jako vlastní linuxový příkaz spustí jeho CLI.

## Než launcher nastavíte

Zaregistrujte spustitelný soubor, který chcete spouštět:

```bash
prefixnest app add my-game --prefix my-game \
  --exe 'Program Files/My Game/game.exe'
```

Ověřte cestu k souboru i datový adresář PrefixNestu. Výchozí datový adresář
je `~/.local/share/prefixnest`. Pokud jste při vytváření prefixu použili
`--data-dir`, předejte stejnou volbu i příkazu launcheru.

Základní příkaz:

```bash
prefixnest [--data-dir /absolute/path/to/data] app run my-game
```

PrefixNest použije runner a prefix zaznamenaný v metadatech. Pro Wine nastaví
`WINEPREFIX`, pro Proton proměnné prostředí compatibility data; v launcheru
proto pro tento příkaz nenastavujte další runner Wine/Proton. Argumenty hry
přidejte za `--`, například:

```bash
prefixnest app run my-game -- --windowed
```

## Lutris

Přidejte hru s runnerem **Linux** a jako spustitelný soubor nastavte binární
soubor `prefixnest` (například `~/.cargo/bin/prefixnest`). Jako argumenty
příkazové řádky zadejte:

```text
--data-dir /absolute/path/to/data app run my-game
```

Při použití výchozího datového adresáře volbu `--data-dir` vynechte. Pro tuto
položku nevybírejte runner Wine v Lutrisu: PrefixNest spouští zaznamenaný
runner sám.

## Heroic

Přidejte hru mimo Steam a nastavte vlastní spustitelný soubor. Jako executable
zvolte binární soubor `prefixnest` a jako argumenty zadejte:

```text
--data-dir /absolute/path/to/data app run my-game
```

Při použití výchozího umístění volbu `--data-dir` vynechte. Zvolte nativní
spuštění pro Linux, ne spuštění příkazu přes další runner Wine nebo Proton.
Přesné názvy voleb se mezi verzemi Heroicu liší.

## Řešení problémů

- Nejdřív spusťte stejný příkaz v terminálu. Chyby PrefixNest vypisuje na
  standardní chybový výstup; úspěšný výstup je JSON na standardním výstupu.
- Příkazem `prefixnest app list` ověřte registraci aplikace a zkontrolujte,
  že launcher používá stejný datový adresář jako při vytváření prefixu.
- Neregistrovaný spustitelný soubor lze spustit příkazem
  `prefixnest prefix run PREFIX PROGRAM -- ARGUMENTS`. U Protonu PrefixNest
  stále použije runner zaznamenaný u prefixu.
- Integrace s launcherem z Wine prefixu nedělá bezpečnostní sandbox. Wine
  a programy pro Windows mohou přistupovat k souborům mimo prefix.
