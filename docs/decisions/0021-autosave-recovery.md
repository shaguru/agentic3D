# Decision 0021: local autosave and recovery copies

Status: accepted

EZEE writes a verified recovery copy outside the project directory when the
committed document is dirty and the configured interval has elapsed. The copy
uses the scene project UUID as its stable filename and is accompanied by a
metadata file containing the source path, content digest, and write time.

Autosave never serializes pending native drafts or a disposable modeling
preview. Those states remain governed by the normal Save/Cancel transaction
because silently capturing a candidate would make recovery appear more
authoritative than the committed document. Risky native modeling operations
request an immediate committed recovery copy before they start.

On startup, EZEE scans only metadata with a matching schema, opens the paired
project, and verifies both the project UUID and content digest before offering
recovery. Opening a recovery copy uses a recovered-project suggested path and
does not overwrite the source project. A successful Save or clean close removes
the matching recovery files. A user can keep a recovery copy for later or
discard it from the recovery dialog.

The preferences file keeps the existing schema version and supplies defaults
when the new autosave fields are absent, so older settings remain readable.
Intervals are bounded to five seconds through one hour to avoid accidental
write storms while still allowing a short interval during testing.
