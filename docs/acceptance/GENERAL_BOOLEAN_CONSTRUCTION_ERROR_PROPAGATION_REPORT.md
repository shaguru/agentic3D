# General Boolean construction-error propagation report

## Scope

The G1 intersection event ledger now combines the existing event interval, a
reconstructed endpoint interval, and the represented-point input roundoff with
checked outward arithmetic when a support key is reused. The aggregate upper
bound is persisted on the canonical event, so later consumers see the same
uncertainty that guarded the reuse decision.

## Refusal contract

- Negative, non-finite, unordered, and overflowing uncertainty operands refuse
  deterministically.
- An outward step that would become infinite refuses instead of producing an
  unbounded interval.
- Event-key reuse updates the interval only after distance and tolerance checks
  succeed; a rejected reuse leaves the event ledger unchanged.
- The existing scalar `construction_error` witness remains available for
  compatibility. The interval is the stronger accumulated diagnostic witness.
- Publication, modifier evaluation, Apply, and scene mutation remain disabled.

## Evidence

The source unit tests cover monotonic outward accumulation, invalid and
overflowing witnesses, and persistence of the aggregate interval across a
same-key reuse. The existing event-ledger and analytic-oracle tests continue to
exercise finite event construction and tolerance refusal.

This is interval-propagation evidence only. It does not certify the complete
predicate/construction proof required to enable a public Boolean modifier or
transactional Apply.
