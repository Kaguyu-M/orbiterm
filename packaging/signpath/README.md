# Signature du code Windows (SignPath)

Le programme `orbiterm.exe` et l'installateur `Orbiterm_X.Y.Z_x64-setup.exe` sont signés
(Authenticode) par [SignPath Foundation](https://signpath.org), qui fournit gratuitement un
certificat aux projets open source. La signature est demandée par `release.yml` depuis les
exécuteurs hébergés par GitHub : SignPath vérifie que les fichiers viennent bien d'une
compilation de ce dépôt avant de les signer.

## Mise en service (une fois le projet accepté par SignPath Foundation)

Dans SignPath :
1. projet `orbiterm` relié au dépôt GitHub `Kaguyu-M/orbiterm` (système de compilation de
   confiance : GitHub.com) ;
2. configuration d'artefact par défaut : le contenu de `artifact-configuration.xml` ;
3. stratégie de signature `release-signing` (certificat de SignPath Foundation, approbation
   manuelle) ;
4. un utilisateur « soumetteur » (CI) et son jeton d'API.

Dans GitHub (Settings → Secrets and variables → Actions) :
- secret `SIGNPATH_API_TOKEN` : le jeton d'API ;
- variable `SIGNPATH_ORGANIZATION_ID` : l'identifiant de l'organisation SignPath. **C'est elle
  qui active la signature** : tant qu'elle n'existe pas, les publications restent non signées.
- facultatif : variables `SIGNPATH_PROJECT_SLUG` (défaut `orbiterm`) et
  `SIGNPATH_SIGNING_POLICY_SLUG` (défaut `release-signing`).

## Déroulement d'une publication signée

Compilation Windows : `tauri build --no-bundle` → **demande n° 1** (orbiterm.exe) → le
programme signé remplace l'original → `tauri bundle` construit l'installateur et le zip
portable avec ce programme (le workflow vérifie qu'il n'a pas été modifié) → **demande n° 2**
(installateur). Chaque demande doit être approuvée dans SignPath (l'approbateur reçoit un
courriel) ; le workflow attend jusqu'à une heure par demande, puis vérifie les signatures
avec `Get-AuthenticodeSignature`.
