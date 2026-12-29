# Strekkodar i Open Drinks

«Finn øl» og «Registrer» brukar same oppslag. Kameraet les biletet lokalt.
Brukaren kan òg skrive koden. API-et kontrollerer lengd og kontrollsiffer,
og lagrar koden som GTIN-14 for å kjenne att ulike skrivemåtar.

1. Ein kjend kode går rett til ølet i felleskatalogen. Gjester kan berre slå opp lokalt.
2. For ein innlogga brukar prøver tenaren Open Food Facts før Kassalapp. Han går vidare ved manglande øltreff, feil eller tidsavbrot. Det er berre produktkoden som blir send av brukarens data. Tenestene kan logge oppslag. [Kassalapp forklarer loggføringa her](https://kassal.app/api/faq).
3. Samanlikn namn, bryggeri og styrke mot etiketten. «Knyt kode» krev stadfesting før alle får same treff. Ulike pakningar kan peike til same øl. Ei eksisterande kopling kan ikkje flyttast med skannaren.
4. Bruk «Søk sjølv» ved tvil. Manglar ølet, kan brukaren rette felta i «Legg til nytt øl». Først «Opprett øl og knyt kode» lagrar bryggeri, øl og kode i éin transaksjon. Eit namnetreff med same bryggeri og kompatibel styrke skal knytast til eksisterande øl.

## Oppsett

- Køyr migreringar før ny API-versjon. `20261229000003_product_sources.sql` set opphav til `manual` på gamle koplingar.
- Lokalt les API-et `KASSALAPP_API_KEY` frå den ignorerte `.env`-fila i prosjektrota. Start API-et på nytt etter endring. Ein tom nøkkel slår av Kassalapp.
- `OPENFOODFACTS_MODE` kan vere `staging` (lokal standard), `live` (Helm) eller `off`. Bruk testmiljøet ved utvikling.
- Før produksjon ber [Open Food Facts](https://openfoodfacts.github.io/openfoodfacts-server/api/) om at ein les vilkåra og fyller ut [skjemaet for API-bruk](https://docs.google.com/forms/d/e/1FAIpQLSdIE3D8qvjC_zRJw1W8OmuHhsWJ_NSckiiniAHlfaVwUZCziQ/viewform).
- I produksjon les Helm nøkkelen frå ein separat Kubernetes Secret med namnet `open-drink-kassalapp` og feltet `api-key` i namnerommet `open-drink-tasting`. Namnet kan endrast med `products.kassalappSecret`. Legg aldri nøkkelverdien i Helm-verdiar, kjeldekode, frontend eller loggar. Etter rotasjon må API-poden startast på nytt.
- Ein kan slå av begge kjeldene og framleis søkje og knyte kodar manuelt.

## Drift og kjelder

`POST /api/products/discover` krev innlogging. API-et held inntil 1024 oppslag i minnet per instans, med seks timar for treff og ti minutt for tomme svar. Ved feil blir det høve til å prøve igjen. Tidsgrensa er 2,4 sekund per kjelde. Samtidige oppslag på same kode deler eit vellukka resultat. Gjenbruk av eit lokalt treff krev ingen eksterne kall.

Instansen avgrensar nye oppslag til 12 per brukar per minutt. Grensene er 15 produktkall per minutt for [Open Food Facts](https://openfoodfacts.github.io/openfoodfacts-server/api/#rate-limits) og 60 per minutt for [Kassalapp](https://kassal.app/api/faq). Ved fleire instansar må ein samordne grensene når dei deler IP eller konto. Følg med på månadskvoten hos Kassalapp.

Tenaren lagrar berre kjeldenamnet på koplinga og opplysningane brukaren stadfestar. Skannaren og ølsida viser kjelda. Rådata, prisar og bilete frå kjeldene blir ikkje lagra i databasen. Open Food Facts nyttar [ODbL](https://opendatacommons.org/licenses/odbl/1-0/). Vurder krava til kreditering og deling av avleidde databasar før vidare distribusjon. Hald eksport av rådata frå Kassalapp utanfor dette.

## Kontroll

- Dei automatiske testane brukar lokale HTTP-svar og isolerte PostgreSQL-databasar. Dei treng ingen API-nøkkel.
- Med ein tom lokal kodetabell kan ein prøve `7030019532011` (Hansa Pilsner) og `7072712010991` (Perler for Svin). Kjeldene kan endre seg. Sjekk at manglande styrke er synleg, og at avbryt ikkje lagrar noko.
- Stadfest éi kopling og prøv den same koden frå ein annan konto. Det skal bli eit lokalt treff. Prøv òg to samtidige forsøk og ein kode utan treff.
