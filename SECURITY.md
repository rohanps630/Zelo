# Security Policy

## Reporting a vulnerability

Please report suspected vulnerabilities through GitHub private
vulnerability reporting for this repository ("Report a vulnerability"
under the Security tab) rather than opening a public issue.

Maintainers: confirm the contact policy and response expectations
here before relying on this channel.

## Scope notes

- The workspace denies `unsafe` code; resource bounds (surface bytes,
  texture/mask caches, timer/wakeup caps, image decode limits) are
  enforced in code and fuzz-tested where practical.
- Accepted transitive advisories are recorded in `docs/AUDITS.md`.
