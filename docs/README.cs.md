# PrefixNest

[![CI](https://github.com/Penguin-DB/prefixnest/actions/workflows/ci.yml/badge.svg)](https://github.com/Penguin-DB/prefixnest/actions/workflows/ci.yml)
[![Licence: MIT OR Apache-2.0](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue.svg)](../README.md#license)

[English](../README.md)

PrefixNest je linuxový nástroj příkazové řádky, který vytváří oddělená
prostředí Wine a Proton z opakovaně použitelných základních prefixů. Nové
prefixy se klonují pomocí reflinků souborového systému: nezměněná data
souborů se mezi kopiemi sdílejí, zatímco zápisy zůstávají vlastní každé
kopii. Není potřeba žádná služba na pozadí ani připojování souborového
systému.

> **Raná verze.** PrefixNest spravuje vlastní základy a prefixy; nemění
> stávající instalace launcherů ani se s nimi automaticky neintegruje.

> **Wine prefix není bezpečnostní sandbox.** Wine, Proton a programy pro
> Windows mohou přistupovat k souborům mimo prefix, včetně cest
> zpřístupněných jeho symbolickými odkazy.

## Proč PrefixNest?

Každé prostředí Wine nebo Proton funguje jako izolovaná kombinace registry,
DLL, komponent, herních nastavení a souborů aplikací. Bez správného oddělení
se jedna hra, test nebo experiment může ovlivnit další. Rekonstrukce čistého
prostředí pak obvykle znamená ruční kopírování, opakování instalace a
náročné dohledávání změn.

PrefixNest tento problém řeší tak, že jeden ověřený základní prefix slouží
jako výchozí bod pro více samostatných prefixů:

- **Úplné oddělení experimentů.** Změny v registru, komponentách a nastavení
  jedné hry se nepřenášejí do ostatních prefixů.
- **Rychlejší a úspornější vytváření kopií.** Reflinky sdílejí nezměněná
  data; prefixy nepotřebují samostatnou kopii každého souboru.
- **Čisté a opakovatelné základy.** Nový prefix začíná známým stavem a lze
  ho poškozený snadno vytvořit znovu.
- **Jednoduchá správa.** Wine i Proton, různé základy a více prefixů můžete
  organizovat pomocí jednoho příkazového rozhraní.
- **Odlehčené běžné používání.** PrefixNest nepotřebuje službu na pozadí ani
  připínání nebo připojování dalšího souborového systému.

Čisté prefixy pomáhají hlavně při hraní více her, testování konfigurací a
spouštění neověřených modulů nebo nástrojů — ale přitom dávají prefixy
spravovatelně na jednom místě. Wine nebo Proton však zůstávají stejným
prostředím, nikoli bezpečnostním sandboxem.

## Obsah

- [Proč PrefixNest?](#proč-prefixnest)
- [Instalace](installation.md)
- [Rychlý start](getting-started.md)
- [Zjednodušený quickstart](getting-started.cs.md#zjednodušení-nastavení)
- [Konfigurace a použití](usage.md)
- [Integrace s launchery](launcher-integration.cs.md)
- [World of Warcraft mimo Steam](getting-started.cs.md#příklad-world-of-warcraft-úplně-mimo-steam)
- [Changelog](../CHANGELOG.md)
- [Licence](#licence)
- [Testy](#testy)

## Testy

Jednotkové testy jsou v `tests/unit/`; integrační testy CLI a skutečných
runnerů v `tests/`. Spusťte `cargo test`.

- CI kontroluje vygenerovaný desktop soubor a registraci „Otevřít pomocí“
  v Ubuntu 22.04 a 24.04. Pod Xvfb následně aktivuje GTK/GIO i KDE KIO
  handler. Oba otevřou dialog pro výběr prefixu a spustí testovací EXE.
  Testuje se aktivace desktop souboru, nikoli kompletní relace GNOME Shellu
  nebo Plasma. Lokálně je nutné nainstalovat `desktop-file-utils`,
  `shared-mime-info`, `libgtk-3-bin`, `kio`, `kde-cli-tools`,
  `libkf5service-bin`, `dbus-x11`, `xvfb`, `xdotool`, `zenity` a příkaz `gio`
  z GLib:

  ```bash
  cargo build --locked
  bash scripts/desktop-integration-test.sh "$PWD/target/debug/prefixnest"
  xvfb-run -a dbus-run-session -- \
    bash scripts/desktop-gui-test.sh "$PWD/target/debug/prefixnest"
  ```

- Po zveřejnění stabilního vydání release workflow nainstaluje předchozí
  podporovanou verzi do izolovaných adresářů a otestuje binární i Cargo
  upgrade a rollback.
- Testy vyžadující skutečné reflinky danou část přeskočí, pokud je dočasný
  souborový systém nepodporuje; pro jejich provedení nastavte `TMPDIR` na
  adresář na Btrfs. Ignorovaný test `reflink_shares_physical_extents` navíc
  vyžaduje `filefrag`.
- Ignorované testy skutečných runnerů vyžadují `PREFIXNEST_TEST_WINE`, nebo
  `PREFIXNEST_TEST_PROTON` a `PREFIXNEST_TEST_STEAM`; používají izolované
  dočasné domovské a datové adresáře. Test Protonu vytváří reflinkovou kopii
  runneru, aby údržba při jeho spuštění neměnila nainstalovanou verzi.
- Pro dodatečné ověření Protontricks nastavte `PREFIXNEST_TEST_STEAM_APP_ID`
  na ID nainstalované aplikace ve Steamu a `PREFIXNEST_TEST_PROTON_VERSION`
  na přesný název nástroje ve Steamu. Test používá nainstalovaný runner přes
  Protontricks s izolovaným adresářem compatibility data.
- Nastavením `PREFIXNEST_TEST_WINETRICKS` se v testu skutečného Wine navíc
  ověří Winetricks.

## Licence

PrefixNest je dostupný pod [Apache License 2.0](../LICENSE-APACHE) nebo
[MIT licencí](../LICENSE-MIT), dle vašeho výběru.
