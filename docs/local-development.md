# Local development

Copy `.env.example` to `.env`; the CLI loads it automatically. Values already
set in the shell take precedence. `.env` is gitignored.

Run these in separate terminals:

```powershell
go run ./cmd/jevalon mock jev
go run ./cmd/jevalon mock laya
go run ./cmd/jevalon tui
go run ./cmd/jevalon simulate
```

Set `JEVALON_CONFIG` in `.env` only when you want to load an alternate YAML
config; the other `JEVALON_*` variables still override its matching settings.
