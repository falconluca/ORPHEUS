# Local CASC record export

The runtime importer uses the pinned DataTool and TACTLib assemblies to export verified content/encoding key records (`orpheus-casc-records-v1`) for map collision chunks, entity placement chunks, prop definitions (`003`), and root models (`00C`) directly on the .NET 8 runtime—without requiring PowerShell 7 (`pwsh`).

```powershell
dotnet run --project .\scripts\tools\casc_records\CascRecords.csproj -c Release "-p:DataToolDir=$dataToolDir" -- $dataToolDir $install enUS enUS --map-chunks 0x0DD0001100000688 --out $outputJson
```

All exported streams are MD5-verified against their CASC content keys before writing JSON. Keep generated records outside the repository.
