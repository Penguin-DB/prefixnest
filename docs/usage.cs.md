# Konfigurace a použití

[English](usage.md) · [README](README.cs.md)

## Konfigurace

PrefixNest čte `~/.config/prefixnest/config.json` (nebo
`$XDG_CONFIG_HOME/prefixnest/config.json`):

```json
{
  "initialization_timeout_seconds": 300,
  "sources": {
    "system-wine": {
      "kind": "wine",
      "path": "/usr/bin/wine"
    },
    "my-proton": {
      "kind": "proton",
      "path": "/absolute/path/to/GE-Proton/proton",
      "steam_path": "/absolute/path/to/Steam"
    },
    "downloaded-wine": {
      "kind": "wine",
      "url": "https://example.org/wine.tar.gz",
      "sha256": "REPLACE_WITH_64_HEX_DIGITS_FROM_A_TRUSTED_SOURCE",
      "subpath": "wine/bin/wine"
    },
    "prepared-wine-base": {
      "kind": "wine-base",
      "url": "https://example.org/wine-prefix.tar.gz",
      "sha256": "REPLACE_WITH_64_HEX_DIGITS_FROM_A_TRUSTED_SOURCE",
      "subpath": "prefix",
      "runner": "system-wine"
    }
  }
}
```

Ukázkové cesty, URL a hashe nahraďte skutečnými hodnotami. Každý zdroj
používá právě jednu absolutní cestu `path` nebo HTTPS adresu `url`.

### Typy zdrojů

| `kind` | Význam |
| --- | --- |
| `wine` | Spustitelný soubor runneru Wine pro inicializaci nových základů |
| `proton` | Runner Proton; vyžaduje také `steam_path` |
| `wine-base`, `proton-base` | Připravený adresář základu k importu; `runner` musí odkazovat na nakonfigurovaný zdroj odpovídajícího typu |

### Stahované zdroje

- Zdroje s URL vyžadují SHA-256 hash a tar archiv komprimovaný pomocí gzip,
  xz nebo zstd; `subpath` vybírá soubor nebo adresář uvnitř archivu.
  Komprese se rozpoznává podle obsahu archivu.
- Stažený archiv je omezen na 8 GiB, extrahované položky na 16 GiB a jeden
  milion položek. Speciální soubory a nepodporovaná globální PAX metadata se
  odmítají.
- Kontrolní součet ověřuje stažená data, nikoli identitu vydavatele: hash
  získejte samostatně z důvěryhodného zdroje.
- Stažené archivy se ukládají do cache podle hashe v datovém adresáři a při
  opětovném použití se extrahované soubory znovu neověřují; chraňte proto
  tento adresář před nežádoucími změnami.
- Zdroje a runnery mohou obsahovat spustitelný kód: používejte jen ty,
  kterým důvěřujete.

### Inicializace základu

Inicializace a následné čekání na wineserver mají každý nastavený časový
limit (`initialization_timeout_seconds`, výchozích 300 sekund). Výstup
runneru se zapisuje do `runner.log` v adresáři základu.

Pokud inicializace selže nebo vyprší časový limit, neúplný základ zůstane
zachován, protože procesy Wine mohou stále běžet. Před jeho ručním
odstraněním tyto procesy zastavte a adresář zkontrolujte.

### Importované základy

Zdroje `wine` a `proton` určují spustitelný soubor runneru pro inicializaci
nového základu. `wine-base` a `proton-base` místo toho importují připravený
adresář:

- Základem Wine je samotný adresář prefixu; základem Protonu je celý adresář
  compatibility data obsahující `pfx` a metadata Protonu.
- Před kopírováním importovaného prefixu zavřete všechny programy, které jej
  používají.
- PrefixNest kontroluje základní strukturu, ale nemůže ověřit, zda
  importovaný základ odpovídá deklarovanému runneru nebo neobsahuje data
  konkrétní hry.
- Import základu používá běžnou kopii a může vyžadovat volné místo
  odpovídající celé jeho velikosti; vytváření herních prefixů vyžaduje
  reflinky.

### Připnutí verzí runnerů

Verze runnerů připněte a jejich soubory zachovejte: metadata zaznamenávají
jejich cesty, nikoli ověřenou verzi každého souboru runneru. Aktualizace
nebo smazání runneru na původním místě může ovlivnit existující prefixy.
Změna konfigurace zdroje neaktualizuje existující základy ani prefixy.
Metadata základu zaznamenávají názvy zdrojů a nakonfigurované hashe archivů,
nikoli hash místního runneru.

### Správa zdrojů z CLI

```bash
prefixnest source add system-wine --kind wine --path /usr/bin/wine
prefixnest source list
prefixnest source remove system-wine
```

- `source add` podporuje také volby `--url`, `--sha256`, `--subpath`,
  `--runner` a `--steam-path` podle typu zdroje. Zdroj při přidání
  nestahuje.
- Odstranění mění pouze konfiguraci, nikoli existující základy, prefixy,
  soubory runnerů nebo cache stažených souborů; odmítne odstranit runner, na
  který odkazuje nakonfigurovaný zdroj základu.
- Aktualizace konfigurace jsou zamykány a atomické. Při úpravě se odmítá
  konfigurační soubor, který je symbolickým odkazem, i neznámá konfigurační
  pole.

### Procházení katalogu vydání

```bash
prefixnest catalog list ge-proton
prefixnest catalog list wine-kron4ek --page 2
prefixnest catalog add my-proton --family ge-proton --tag GE-Proton10-1 \
  --asset GE-Proton10-1.tar.gz --subpath GE-Proton10-1/proton \
  --steam-path /absolute/path/to/Steam
```

Katalog vypisuje GitHub Releases pro GE-Proton a Kron4ek Wine po stránkách
o 30 vydáních. Z výpisu vyberte přesný tag a archiv a pomocí `--subpath`
zadejte relativní cestu k runneru uvnitř archivu. Výše uvedený příklad je
ilustrativní; ověřte si aktuální výpis a strukturu archivu.

`catalog add` zaregistruje SHA-256 poskytnutý GitHubem a odmítne soubory bez
tohoto hashe. Hash není nezávislým podpisem vydavatele; pokud vám záleží na
ověření jeho identity, ověřte jej samostatně. Stažení a extrakce proběhnou
až při vytváření základu.

## Použití

### Vytváření základů a prefixů

```bash
prefixnest base create wine-base --source system-wine
prefixnest prefix create my-game --base wine-base
prefixnest base list
prefixnest prefix list
```

Výchozí datový adresář je `~/.local/share/prefixnest` nebo
`$XDG_DATA_HOME/prefixnest`. Jiná umístění zvolíte pomocí
`--config /absolute/config.json` a `--data-dir /absolute/data`. Datový
adresář umístěte na souborový systém, kde mají být prefixy uloženy —
PrefixNest existující prefixy nepřesouvá.

Vytvoření prefixu jinde na stejném souborovém systému podporujícím reflinky:

```bash
prefixnest prefix create my-game --base wine-base --path /absolute/path/to/my-game
```

- Nadřazený adresář musí existovat a cílová cesta nesmí existovat, ani jako
  symbolický odkaz.
- Cesta označuje adresář prefixu Wine nebo **celý** adresář compatibility
  data Protonu, nikoli jeho podadresář `pfx`.
- PrefixNest vytvoří reflinkovou kopii v dočasném sousedním adresáři
  a zpřístupní ji bez přepsání existujícího cíle. Pokud operace selže po
  zpřístupnění, adresář zachová a oznámí jeho umístění k ruční kontrole.

### Spouštění se zaznamenaným runnerem

`prefix create` vrací JSON obsahující `path`, `kind`, `runner`, `base`
a `steam_path`:

- **Wine:** při spuštění zaznamenaným runnerem nastavte `WINEPREFIX` na
  hodnotu `path`.
- **Proton:** `path` je cesta k `pfx`; nastavte `STEAM_COMPAT_DATA_PATH` na
  jeho nadřazený adresář a `STEAM_COMPAT_CLIENT_INSTALL_PATH` na
  `steam_path`, poté použijte zaznamenaný runner Protonu.

Skutečná integrace s launcherem či runtime může vyžadovat další nastavení
prostředí.

### Komponenty a konfigurace

Komponenty nebo nastavení Winetricks lze nainstalovat do základu před
vytvořením herních prefixů nebo do jednotlivého prefixu:

```bash
prefixnest base install wine-base corefonts
prefixnest base configure wine-base
prefixnest prefix create my-game --base wine-base
prefixnest prefix install my-game vcrun2022
prefixnest prefix configure my-game
```

`configure` otevře `winecfg`; názvy komponent a nastavení jsou příkazy
Winetricks. Volby Winetricks předávejte za `--`, například
`prefixnest prefix install my-game -- -q win10`.

Mějte na paměti:

- Winetricks může stahovat a spouštět instalátory třetích stran a vyžadovat
  interakci nebo souhlas s licencí. Uživatel musí těmto instalátorům
  důvěřovat.
- Neúspěšná operace může ponechat změny v cílovém prostředí; automatický
  návrat změn není k dispozici.
- Změny základu ovlivní pouze následně vytvořené prefixy, nikoli již
  existující kopie.
- Před úpravou základu nebo instalací komponent do prefixu zavřete jeho
  programy. Instalace komponent čeká na ukončení procesů Wine; přetrvávající
  proces může čekání prodloužit.

Pro Proton zadejte ID nainstalované aplikace ve Steamu a přesný název
nástroje Proton známý Steamu:

```bash
protontricks -l
prefixnest prefix install my-proton-game --steam-app-id 12345 \
  --proton-version GE-Proton11-17-x86_64 -- -q win10
```

Stejné volby fungují i s `base install`. Aplikace ze Steamu slouží k výběru
runtime; PrefixNest předá vlastní cestu k compatibility data. Protontricks
a Winetricks musí být dostupné v `PATH` a Steam musí znát aplikaci i zadanou
verzi Protonu. Před spuštěním Winetricks PrefixNest ověří, že Protontricks
vybral zaznamenaný runner a zamýšlený prefix; nesoulad je chyba. Instalace
z Flatpaku mohou vyžadovat wrapper dostupný na hostitelském systému
a oprávnění k souborům. Ne každá verze Protonu, runtime nebo příkaz
Winetricks je kompatibilní.

### Instalace a spouštění aplikací

EXE nebo MSI lze přímo spustit ve spravovaném prefixu:

```bash
prefixnest desktop open --prefix my-game /absolutni/cesta/k/setup.exe
prefixnest desktop open --prefix my-game /absolutni/cesta/k/setup.msi
```

Pro otevření přes správce souborů a dvojklik nejprve nainstalujte volitelnou
položku:

```bash
# Při každém otevření vybrat prefix:
prefixnest desktop install
# Nebo použít jeden prefix; --replace aktualizuje existující položku:
prefixnest desktop install --prefix my-game --replace
```

Ve správci souborů zvolte v nabídce **Otevřít pomocí** položku „PrefixNest
Windows program“; chcete-li ji používat při dvojkliku, nastavte ji tam jako
výchozí. Instalace výchozí asociace nemění. Výběr prefixu vyžaduje `zenity`,
instalace `update-desktop-database` (desktop-file-utils) a položka používá
terminálový emulátor. Položka zaznamenává aktuální spustitelný soubor
a datový adresář: při jejich změně ji nainstalujte znovu pomocí `--replace`.
EXE se spouští přímo, MSI přes `msiexec /i` a vyžaduje, aby disk `Z:` prefixu
ukazoval na `/`. Soubory se spouští bez sandboxu: otevírejte jen programy,
kterým důvěřujete.

```bash
prefixnest app install my-game /absolute/path/to/setup.exe -- /silent
prefixnest app discover my-game
prefixnest app add my-game --prefix my-game --exe 'Program Files/My Game/game.exe'
prefixnest app list
prefixnest app run my-game -- --example-argument
prefixnest app remove my-game

prefixnest prefix run my-game cmd.exe -- /c echo hello
```

`app install` spustí instalátor, počká na ukončení jeho procesů Wine a vrátí
kandidáty na spustitelné soubory v JSON. `app discover` je vypíše znovu.
Kandidáty jsou soubory `.exe` uvnitř `drive_c` s cestou relativní k tomuto
adresáři; systémový adresář Windows a symbolické odkazy se neprohledávají.
Jde o seznam kandidátů, nikoli automatické určení správné hry: vyberte ji
pomocí `app add`.

Aplikace nainstalované mimo `drive_c` nelze vyhledat ani zaregistrovat, ale
lze je spustit pomocí `prefix run`. MSI instalátor lze spustit s jeho cestou
pro Windows pomocí `prefix run my-game msiexec.exe -- /i 'Z:\path\to\setup.msi'`.

- Argumenty za `--` se předávají programu bez interpretace shellem.
- Spouštěcí argumenty se zadávají při každém spuštění; metadata aplikace je
  neukládají.
- Příkazy čekají na spuštěný proces a jeho standardní výstup posílají na
  chybový výstup, aby standardní výstup zůstal vyhrazen JSON.
- `app remove` pouze zruší registraci, soubory nemaže. Před odstraněním
  prefixu zrušte registraci jeho aplikací.
- PrefixNest umožňuje souběžné spouštění v prefixu, ale během spouštění nebo
  instalace brání vlastním konfliktním operacím a odstranění prefixu.

### Zálohování a obnova prefixů

Zálohujte spravovaný prefix po zavření jeho programů a obnovte jej pod novým
jménem:

```bash
prefixnest prefix backup my-game --output ./my-game.tar.zst
prefixnest prefix restore ./my-game.tar.zst --name my-game-restored
```

Záloha obsahuje data prefixu a metadata runneru Wine/Protonu; symbolické
odkazy Wine zachovává. Prefixy registrované na externích cestách se
vynechávají a zálohování odmítne procházet připojené souborové systémy.
Archiv je omezen na 128 GiB rozbalených dat a milion položek. Obnova nikdy
nepřepisuje existující prefix. Archiv neobsahuje Wine, Proton, Steam ani
opakovaně použitelný základ; uložené cesty k runneru a Steamu jsou absolutní
cesty z původní instalace a na obnovovaném systému musí být dostupné.

### Odstraňování prefixů a základů

Před odstraněním prostředí zavřete všechny programy, které jej používají:

```bash
prefixnest prefix remove my-game --yes
prefixnest base remove wine-base --yes
```

Odstranění prefixu uloženého ve spravovaném datovém adresáři smaže vše
uvnitř, včetně her a uložených pozic. U prefixu vytvořeného pomocí `--path`
běžné odstranění pouze zruší registraci a soubory ponechá. Pro smazání
těchto souborů použijte
`prefixnest prefix remove my-game --delete-files --yes`. Před smazáním se
ověřuje identita původního externího adresáře, odmítají se přípojné body
v něm nebo pod ním a kontroluje se příslušný wineserver. Položky se odstraňují
relativně k otevřeným adresářům a bez následování symbolických odkazů. Základ
nelze odstranit, dokud na něj odkazuje spravovaný prefix.

### Souběh a bezpečnostní poznámky

- Kontroly při odstraňování nemohou zabránit jinému procesu současně spustit
  Wine, nahradit cesty nebo změnit připojené souborové systémy; během
  operací PrefixNest proto ponechte prostředí zavřené a neměňte jeho
  adresáře ani připojení.
- Runner musí být dostupný pro kontroly wineserveru. Zrušení registrace
  externího prefixu bez smazání souborů tyto kontroly neprovádí.
- Během vytváření kopií musí základ zůstat nezměněný. PrefixNest koordinuje
  své vlastní operace, ale nemůže zabránit jiným programům měnit základ.
- Pokud je inicializace nebo kopírování přerušeno, může být nutné neúplný
  adresář před opětovným použitím názvu ručně zkontrolovat a uklidit.
