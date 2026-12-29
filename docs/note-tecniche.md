# Note tecniche: focus e incolla su Windows

Emulatore (Wine 9, Blocco note): 50 aperture, 50 chiusure, 41 incolla su 41 arrivati nel testo.
Confermato poi su un PC reale con editor di testo, Word, browser ed Esplora file.

Accorgimenti usati nel programma:

1. Registrare la scorciatoia su una finestra solo messaggi, non sul thread.
2. Restituire il focus all'app **prima** di nascondere il menu, anche con Esc e con la scorciatoia.
3. Dopo il cambio di finestra, attendere che il controllo interno abbia il focus (`GetGUIThreadInfo`), poi 40 ms.
4. Prima di Ctrl+V inviare sempre il rilascio di Maiusc e Alt, con Ctrl già premuto: l'app non ha visto quello reale.
5. winit ignora il puntatore se ricompare nella stessa posizione della finestra: all'apertura va riletto con `GetCursorPos`, altrimenti il primo clic può andare perso.
6. "Tasti inviati" non vuol dire "incollato": i test devono controllare il testo arrivato.
7. Con Maiusc tenuto premuto l'incolla ha aspettato fino a 0,5 s. L'attesa si può togliere: i rilasci e Ctrl+V partono in un unico blocco non interrompibile.
