# Instalace

[English](installation.md) · [README](README.cs.md)

## Požadavky

- **Linux**, Rust a Cargo pro sestavení a GNU `cp` za běhu.
- **Souborový systém podporující reflinky** (příkladem je Btrfs), se
  základem i prefixem na stejném souborovém systému a nastavením připojení,
  které reflinky podporuje. Běžné kopírování se jako náhradní řešení
  nepoužívá.
- **Runner Wine nebo Proton** — místní instalace nebo důvěryhodný archiv
  runneru. Proton navíc vyžaduje cestu k instalaci Steamu a své běhové
  závislosti.
- **Winetricks** pro instalaci komponent; Proton vyžaduje také Protontricks
  a nainstalovanou aplikaci ve Steamu, podle níž Protontricks zvolí runtime.
- **`/proc/self/mountinfo`** pro bezpečné odstranění; vytváření prefixů na
  externích cestách vyžaduje linuxové `renameat2` a podporu
  `RENAME_NOREPLACE` v souborovém systému.

## Sestavení a instalace

Sestavení spustíte pomocí `cargo build --release`; výsledný soubor je
`target/release/prefixnest`.

Nejnovější verzi z veřejného GitHub repozitáře nainstalujete příkazem:

```bash
cargo install --git https://github.com/Penguin-DB/prefixnest.git --locked
```

Vydání označená verzovacím tagem nabízejí také hotové archivy pro
`x86_64-unknown-linux-gnu` a `aarch64-unknown-linux-gnu` na stránce
[GitHub Releases](https://github.com/Penguin-DB/prefixnest/releases).
Každý obsahuje spustitelný soubor, nápovědy pro shelly, man stránku a licenci
s dokumentací projektu. Binární soubory vyžadují Linux s glibc a `liblzma`.
Vydání obsahují také balíčky `.deb` pro Debian/Ubuntu a `.rpm` pro Fedoru
a kompatibilní distribuce, pro x86_64 i ARM64. Balíčky instalují CLI,
man stránku a nápovědy pro Bash, Fish a Zsh:

```bash
sudo apt install ./prefixnest_*_amd64.deb
# Nebo ve Fedoře:
sudo dnf install ./prefixnest-*-x86_64-unknown-linux-gnu.rpm
```

Instalace z balíčku se aktualizuje správcem balíčků; `prefixnest upgrade`
aktualizuje pouze podporované uživatelské instalace binárního souboru nebo
Cargo. Vydání obsahují také `SBOM-cargo.json`, seznam závislostí ve formátu
CycloneDX.
Stáhněte archiv pro svou architekturu i `SHA256SUMS` a ověřte jej příkazem
`sha256sum --ignore-missing -c SHA256SUMS`; soubor zahrnuje archiv, balíčky
i SBOM. Kontrolní součet odhalí poškození, není však podpisem vydavatele.
GitHub navíc ukládá podepsanou attestaci sestavení ke každému archivu,
balíčku i SBOM. Ověřit ji lze pomocí GitHub CLI:

```bash
gh attestation verify ./prefixnest-vX.Y.Z-aarch64-unknown-linux-gnu.tar.gz \
  --repo Penguin-DB/prefixnest
```

`X.Y.Z` nahraďte verzí vydání a ověřte stažený artefakt. Po ověření archivu
jej rozbalte a jeho `bin/prefixnest` nainstalujte jako
`~/.local/bin/prefixnest`, pokud chcete používat upgrade binárního souboru.
Zajistěte, aby byl adresář `~/.local/bin` v proměnné `PATH`.

Vydání se sestavují připnutým toolchainem Rust z `rust-toolchain.toml`.
Workflow sestaví binární soubor dvakrát z různých cest ke zdrojům a vyžaduje
shodu bajt po bajtu. Kontrolu lze spustit i místně:

```bash
bash scripts/verify-reproducible-build.sh x86_64-unknown-linux-gnu
```

S GNU Make:

| Cíl | Účinek |
| --- | --- |
| `make` | Vývojové sestavení |
| `make release` | Sestavení pro vydání |
| `make install` | Instalace CLI pomocí Carga (ve výchozím nastavení do `~/.cargo/bin`) |
| `make check` | Kontrola formátování, Clippy a testy |
| `make fmt-check`, `make lint`, `make test` | Jednotlivé kontroly z `make check` |
| `make fmt` | Naformátování kódu |
| `make clean` | Odstranění souborů vzniklých sestavením pomocí Carga |

Úspěšné příkazy vypisují JSON na standardní výstup; průběh a chyby míří na
standardní chybový výstup. Výstup inicializace se ukládá do logu základu.
Úspěch má návratový kód 0, chyba nenulový.

Nápovědy pro shell nebo man stránku lze vygenerovat na standardní výstup:

```bash
prefixnest generate completions bash > prefixnest.bash
prefixnest generate man > prefixnest.1
```

Místo `bash` lze použít `elvish`, `fish`, `powershell` nebo `zsh`.
`make docs` vygeneruje nápovědy pro všechny podporované shelly a man stránku
do adresáře `target/`.

### Kontrola verze a upgrade

```bash
prefixnest version
prefixnest version --check
prefixnest version --check --prerelease
prefixnest upgrade --method binary --yes
# Nebo pro instalaci pomocí Carga:
prefixnest upgrade --method cargo --yes
# Návrat na konkrétní starší vydání:
prefixnest rollback --version 0.2.0 --method binary --yes
```

`version` vypíše verzi jako JSON; `--check` zjišťuje nejnovější stabilní
vydání na GitHubu. Kontrola probíhá pouze na požádání, nikoli na pozadí.
Upgrade nainstaluje jen novější verzi a vyžaduje potvrzení `--yes`. Tyto
příkazy neinicializují datový adresář. Síťové chyby, omezení GitHub API
a chyby ověření jsou hlášeny jako chyby, nikoli jako aktuální verze.
Pokud je nastaveno `GH_TOKEN` nebo `GITHUB_TOKEN`, PrefixNest jej použije pro
autentizované požadavky API a odešle jej pouze přes HTTPS na `api.github.com`.
Volba `--prerelease` u `version --check` nebo `upgrade` zahrne také
předběžná vydání a vybírá podle sémantické verze. `rollback` výslovně
vybírá starší vydání, včetně předběžného, pokud jej zadáte. Mění jen
spustitelný soubor, nikoli data, konfiguraci, nápovědy shellů či man stránky;
starší verze nemusí být kompatibilní s daty změněnými novější verzí. Data
proto nejprve zálohujte.

Binární metoda vyžaduje sestavení pro glibc x86_64 či ARM64, nástroj `gh`
s přístupem k GitHub attestacím a spuštěný program v `~/.local/bin/prefixnest`.
Před výměnou ověří SHA-256 archivu podle GitHubu a podepsanou provenienci
pro tento repozitář, release workflow a tag. Metoda Cargo vyžaduje Cargo
a spuštěný program v `$CARGO_HOME/bin/prefixnest` (nebo
`~/.cargo/bin/prefixnest`); sestaví vydaný Git tag s `--locked`. Metoda Cargo
důvěřuje repozitáři a tagu a **neověřuje** attestaci binárního souboru.
Žádná z metod neaktualizuje systémové instalace spravované balíčkovacím
nástrojem, nápovědy shellů ani man stránky; použijte správce balíčků nebo
tyto soubory aktualizujte zvlášť.
