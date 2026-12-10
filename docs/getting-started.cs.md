# Rychlý start

[English](getting-started.md) · [README](README.cs.md)

## Rychlý start

```bash
# Registrace místního runneru Wine
prefixnest source add system-wine --kind wine --path /usr/bin/wine

# Inicializace opakovaně použitelného základu a klon prefixu pro hru
prefixnest base create wine-base --source system-wine
prefixnest prefix create my-game --base wine-base

# Vyzkoušení
prefixnest prefix run my-game cmd.exe -- /c echo hello
```

Následující části podrobně popisují konfiguraci, Proton, stahované runnery,
komponenty Winetricks, aplikace a odstraňování.

Příkaz `prefixnest doctor` zkontroluje vybraný datový adresář, informace
o přípojných bodech, nakonfigurované zdroje runnerů, strukturu každého
spravovaného prefixu, dostupnost jeho runneru a wineserveru i volitelné
nástroje pro instalaci komponent. Vypíše JSON, Wine nespouští, vzdálené
zdroje nestahuje a při chybě povinné kontroly skončí nenulovým návratovým
kódem.

### Zjednodušení nastavení

Příkaz `quickstart` může jedním krokem vytvořit základ, izolovaný prefix
a případně instalovat i zaregistrovat aplikaci:

```bash
prefixnest quickstart wow \
  --source system-wine \
  --installer /absolutni/cesta/k/Installer.exe \
  --exe 'World of Warcraft/_retail_/Wow.exe' \
  --run
```

Zdrojem vznikne základ pojmenovaný `<nazev-aplikace>-base`; prefix i
registrovaná aplikace dostanou název aplikace. Pokud základ už existuje
a patří ke stejnému zdroji, `quickstart` ho použije. Jinak lze použít
existující základ:

```bash
prefixnest quickstart wow \
  --base gaming-base \
  --installer /absolutni/cesta/k/Installer.exe \
  --exe 'World of Warcraft/_retail_/Wow.exe'
```

Pro GE-Proton použijte odpovídající Proton zdroj:

```bash
prefixnest quickstart wow \
  --source ge-proton \
  --installer /absolutni/cesta/k/Installer.exe \
  --exe 'World of Warcraft/_retail_/Wow.exe' \
  --run
```

Příkaz vypíše JSON s prefixem, základem, nalezenými spustitelnými soubory
a registrovanou aplikací. Pokud nechcete instalovat ani registrovat program,
zůstane vytvořený pouze prefix:

```bash
prefixnest quickstart wow --source system-wine --prefix-only
```

Příklady spouštění registrovaných aplikací z Lutrisu nebo Heroicu najdete
v [návodu k integraci s launchery](launcher-integration.cs.md).

### Instalace her a launcherů

PrefixNest může spravovat instalátor Windows hry, ale nenahrazuje Steam ani
Lutris. Postup závisí na tom, jak je hra distribuovaná:

**Windows hra mimo Steam**

Vytvořte Wine nebo Proton prefix, spusťte instalátor uvnitř něj, najděte
nainstalovaný spustitelný soubor, zaregistrujte ho a spusťte:

```bash
prefixnest prefix create my-game --base wine-base
prefixnest app install my-game /absolutni/cesta/k/game-setup.exe
prefixnest app discover my-game
prefixnest app add my-game-app --prefix my-game \
  --exe 'Program Files/Example Game/game.exe'
prefixnest app run my-game-app
```

Cesta k spustitelnému souboru musí být jednou z cest vypsaných příkazem
`app discover`. Tiché volby instalátoru předáte za `--`, například
`prefixnest app install my-game setup.exe -- /silent`.

#### Příklad: World of Warcraft úplně mimo Steam

Tento příklad nainstaluje a spustí WoW bez přidání do Steamu nebo Lutrisu:

```bash
# Připravte samostatné prostředí Wine
prefixnest source add system-wine --kind wine --path /usr/bin/wine
prefixnest base create wow-wine-base --source system-wine
prefixnest prefix create wow-wine --base wow-wine-base

# Spusťte stažený instalátor WoW nebo Battle.net
prefixnest app install wow-wine /absolutni/cesta/k/Installer.exe
prefixnest app discover wow-wine

# Zaregistrujte launcher nebo herní spustitelný soubor z výpisu app discover
prefixnest app add wow-wine-app --prefix wow-wine \
  --exe 'World of Warcraft/_retail_/Wow.exe'
prefixnest app run wow-wine-app
```

Použijte přesnou relativní cestu vypsanou příkazem `app discover`; cestu,
název programu i umístění může vydavatel měnit. Stejný prefix může mít zvlášť
registrovaný Battle.net Launcher i správce doplňků. PrefixNest WoW
nainstalovanou kopii neaktualizuje ani ji nepřidá do žádného launcheru.

Stejný samostatný postup lze použít s GE-Protonem. Nejprve zaregistrujte runner
a cestu k instalaci Steamu. Samotný GE-Proton se nepouští přes Steam; Steam
se musí zaznamenat, protože Proton vyžaduje cestu k jeho instalaci:

```bash
prefixnest source add ge-proton --kind proton \
  --path /absolutni/cesta/k/GE-Protonu/proton \
  --steam-path /absolutni/cesta/ke/Steamu
prefixnest base create wow-proton-base --source ge-proton
prefixnest prefix create wow-ge-proton --base wow-proton-base

prefixnest app install wow-ge-proton /absolutni/cesta/k/Installer.exe
prefixnest app discover wow-ge-proton
prefixnest app add wow-ge-proton-app --prefix wow-ge-proton \
  --exe 'World of Warcraft/_retail_/Wow.exe'
prefixnest app run wow-ge-proton-app
```

V Lutrisu nebo jiném launcheru nastavte jako příkaz
`app run wow-ge-proton-app` přes nativní Linux a nepřidávejte další Proton
runner. WoW nemusí být do Steamu zaregistrovaná hra. Kompatibilita
GE-Protonu se může lišit podle verze WoW i launcheru; cestu a nastavení
proto ověřte pomocí `app discover`.

**Existující Windows hra ze Steamu**

PrefixNest neupravuje existující knihovnu Steamu ani prefixy Protonu, které
spravuje Steam. U her a prefixů, které už Steam spravuje, pokračujte ve Steamu.
Samostatnou kopii spravovanou PrefixNestem vytvoříte tak, že zaregistrujete
Proton, vytvoříte prefix, nainstalujete do něj hru a zaregistrujete
spustitelný soubor. Pro komponenty Protonu, ID aplikace Steamu a Protontricks
slouží část [Komponenty a konfigurace](#komponenty-a-konfigurace).

Steam není nutný pro každý typ instalace, prefixy Protonu ale zaznamenávají
cestu k instalaci Steamu a potřebují odpovídající runtime Steamu.

**Steam nebo jiný Windows launcher**

Windows Steam lze nainstalovat do Wine základu jako jinou Windows aplikaci:

```bash
prefixnest prefix create steam-wine --base wine-base
prefixnest app install steam-wine /absolutni/cesta/k/SteamSetup.exe
prefixnest app discover steam-wine
prefixnest app add steam-windows --prefix steam-wine \
  --exe 'Program Files/Steam/Steam.exe'
prefixnest app run steam-windows
```

Jde o samostatnou Windows instalaci Steamu spravovanou PrefixNestem. Nevytvoří
ani nenahradí Proton prefix používaný linuxovou instalací Steamu. Nativní
linuxový Steam i nativní linuxové hry v Lutrisu se obvykle spouštějí normálně
a Wine prefix nepotřebují.

**Lutris**

Přidejte hru v Lutrisu s runnerem **Linux**. Jako spustitelný soubor nastavte
`prefixnest` a jako argumenty:

```text
app run my-game-app
```

Při vlastním `--data-dir` použijte
`--data-dir /absolutni/cesta/k/data app run my-game-app`. Druhý runner Wine ani
Proton pro tuto položku Lutrisu nenastavujte; PrefixNest spustí runner
zaznamenaný u prefixu. Lutris může stejným příkazem PrefixNest spustit i
instalátor Windows Steamu nebo jinou Windows aplikaci.

Lutris, Heroic i Steam mohou spolu s PrefixNestem fungovat vedle sebe, ale
existující instalace launcherů PrefixNest neupravuje. Jeho úloha je spravovat
prefix a spustit registrovanou aplikaci uvnitř něj.

### Příklad pro začátečníky: oddělená prostředí pro dvě hry

Pokud už máte nainstalované Wine a datový adresář leží na souborovém systému
podporujícím reflinky, můžete jednou připravit základ a vytvořit samostatné
prostředí pro každou hru:

```bash
# Nastavte cestu ke stávajícímu Wine v systému
prefixnest source add system-wine --kind wine --path /usr/bin/wine

# Vytvořte čistý, opakovaně použitelný základ
prefixnest base create gaming-base --source system-wine

# Každá hra dostane vlastní prefix
prefixnest prefix create game-a --base gaming-base
prefixnest prefix create game-b --base gaming-base

# Nainstalujte Windows hru do game-a a zjistěte cestu k jejímu programu
prefixnest app install game-a /absolutni/cesta/ke/game-setup.exe
prefixnest app discover game-a

# Použijte jednu z cest vypsaných příkazem app discover
prefixnest app add game-a-app --prefix game-a \
  --exe 'Program Files/Example Game/game.exe'
prefixnest app run game-a-app
```

Základ je opakovaně použitelný výchozí stav; každý herní prefix má vlastní
změny, nastavení i případné uložené pozice, pokud jsou uvnitř prefixu.
Díky reflinkům mohou nové prefixy zpočátku sdílet nezměněná data se základem,
místo aby vznikla úplná nezávislá kopie; pozdější zápisy jsou oddělené.
Šetří to místo a usnadňuje oddělit závislosti nebo experimenty pro různé
hry. Pozdější změny základu neaktualizují již vytvořené prefixy. Oddělení
slouží k organizaci a kompatibilitě, nikoli jako bezpečnostní izolace:
programy Wine mohou přistupovat i k souborům mimo prefix.
