# Python reference and optional client bridge

This directory retains the MIT-licensed Python source used by the optional WPF client bridge and independent native readers. Rust remains authoritative for gameplay. No virtual environment, client, runtime, account data or captured traffic is included.

```powershell
python -m venv ORPHEUS-main/.venv
ORPHEUS-main/.venv/Scripts/python.exe -m pip install -e ORPHEUS-main
```

Original notices are preserved in [LICENSE](LICENSE); contributor and research credits are listed in [the project credits](../CREDITS.md). Runtime extraction also fetches its separately pinned public tools as documented in [the runtime guide](../data/README.md).
