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

## Příklad s Protonem

Zaregistrujte nainstalovaný Proton nebo GE-Proton a instalaci Steamu, kterou
runner používá. Zadejte absolutní cestu ke spustitelnému souboru `proton`:

```bash
prefixnest source add my-proton --kind proton \
  --path /absolutni/cesta/k/Protonu/proton \
  --steam-path /absolutni/cesta/ke/Steamu
prefixnest base create proton-base --source my-proton
prefixnest prefix create my-proton-game --base proton-base
```

Nainstalujte hru do prefixu a zaregistrujte cestu ke spustitelnému souboru,
kterou vypíše `app discover`:

```bash
prefixnest app install my-proton-game /absolutni/cesta/ke/game-setup.exe
prefixnest app discover my-proton-game
prefixnest app add my-proton-game-app --prefix my-proton-game \
  --exe 'Program Files/Example Game/game.exe'
prefixnest app run my-proton-game-app
```

Cesta pro `--exe` musí odpovídat jedné z nalezených cest. PrefixNest při
spuštění aplikace použije zaznamenaný Proton i cestu ke Steamu. V Lutrisu
nebo Heroicu zvolte nativní spuštění pro Linux a nastavte příkaz
`prefixnest app run` podle následujících částí; nespouštějte jej přes další
runner Proton. Při použití vlastního datového adresáře předejte stejnou
hodnotu `--data-dir` při vytváření prefixu i spouštění aplikace.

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
- Příkazem `prefixnest doctor` zkontrolujte souborový systém dat a cesty
  nakonfigurovaných runnerů, než začnete hledat chybu v nastavení launcheru.
- Příkazem `prefixnest app list` ověřte registraci aplikace a zkontrolujte,
  že launcher používá stejný datový adresář jako při vytváření prefixu.
- Neregistrovaný spustitelný soubor lze spustit příkazem
  `prefixnest prefix run PREFIX PROGRAM -- ARGUMENTS`. U Protonu PrefixNest
  stále použije runner zaznamenaný u prefixu.
- Integrace s launcherem z Wine prefixu nedělá bezpečnostní sandbox. Wine
  a programy pro Windows mohou přistupovat k souborům mimo prefix.
