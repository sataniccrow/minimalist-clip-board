# Minimalist Clip Board

*[Read this in English](README.md)*

Questo progetto è completamente vibe coded: codice, test e documentazione sono stati scritti da un assistente IA (Claude, di Anthropic).

Cronologia degli appunti per Windows. Nessuna funzione di rete.

## Installazione

Metti `minimalist-clip-board.exe` in una cartella definitiva e avvialo: l'avvio automatico punta a quel percorso. Chiudi Ditto, o cambia la sua scorciatoia, per non avere due cronologie.

## Uso

| Tasto | Effetto |
|---|---|
| Maiusc+Alt+V | Apre o chiude il menu (configurabile) |
| 1-9, Invio, clic | Incolla l'elemento |
| Maiusc+Invio (configurabile), Maiusc+1-9 | Incolla solo il testo |
| Ctrl+1-9 | Sceglie mentre stai cercando |
| Ctrl+P | Fissa o sblocca |
| Cestino sulla riga, Canc | Elimina (Ctrl+Canc mentre stai cercando) |
| Esc | Chiude |

"Pulisci tutto" nelle Impostazioni elimina l'intera cronologia, fissati compresi, e svuota gli appunti di Windows. "Svuota cronologia" dall'icona conserva i fissati.

L'interfaccia parte in inglese: per averla in italiano apri Settings e, sotto General, scegli Italiano alla voce Language, poi premi Save.

Le impostazioni si aprono dal menu o con il tasto destro sull'icona vicino all'orologio.

## Dati

In `%LOCALAPPDATA%\GestoreAppunti`: `cronologia.db` (non cifrata), `impostazioni.toml`, `registro.txt` (solo eventi ed errori). La cartella conserva il nome precedente del programma, così chi lo usava già ritrova cronologia e impostazioni.

## Disinstallazione

Togli la spunta "Avvia con il computer" e salva, scegli Esci dall'icona, poi elimina il programma e la cartella dei dati.

## Limiti

- I programmi esclusi si riconoscono dalla finestra che ha copiato: pochi programmi non la dichiarano e non si possono escludere.
- La cronologia di Windows (Win+V) è separata e non viene toccata.
- Nei programmi avviati come amministratore l'incolla automatico non è possibile: l'elemento resta negli appunti.
- Si salvano testo, HTML, RTF, immagini e percorsi dei file. Le celle di Excel possono perdere le formule.

## Compilazione

Serve [Rust](https://rustup.rs). Su Windows, con gli strumenti C++ di Visual Studio:

```
cargo test -p minimalist-clip-board-core
cargo build --release -p minimalist-clip-board
```

Il risultato è `target/release/minimalist-clip-board.exe`.

Da Linux, con `gcc-mingw-w64-x86-64`:

```
rustup target add x86_64-pc-windows-gnu
cargo build --release -p minimalist-clip-board --target x86_64-pc-windows-gnu
```

A ogni push GitHub Actions esegue i test e prepara l'eseguibile, scaricabile dalla pagina dell'esecuzione.

## Struttura

- `core/`: cronologia, limiti, ricerca, impostazioni e decisioni sui tasti. Non dipende dal sistema operativo.
- `app/`: finestra, lavoro in background e, in `app/src/win/`, tutto ciò che è specifico di Windows.
- `docs/technical-notes.md` (in inglese): accorgimenti per restituire il focus e incollare in modo affidabile.

## Licenza

[GPL-3.0](LICENSE): puoi usare, modificare e ridistribuire il programma; chi ne distribuisce una versione deve fornirne il codice sorgente con la stessa licenza.

## Componenti di terze parti

Elenco e licenze in `THIRD-PARTY.md`.
