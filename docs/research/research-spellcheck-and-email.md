# Desktop spellcheck and email digests

## Follow-up — shared desktop and mobile engine

Spellbook was selected for ion-of-notes. The initial desktop implementation
loads user-provided UTF-8 dictionary pairs (spec-186).

**Evaluate Spellbook first and use upstream Hunspell as the comparison and
fallback.** Linux, Android and iOS are future client targets. A single local
Rust engine lets clients share the same dictionary versions and spelling
behavior. Spellbook loads Hunspell `.aff` and `.dic` files, checks words and
generates suggestions. Upstream describes it as alpha, with limits around
complex compounds and phonetic suggestions. Actual client builds and results
with our dictionaries still need validation. [Spellbook](https://github.com/helix-editor/spellbook)

| Alternative | Trade-off |
| --- | --- |
| Upstream Hunspell | Mature engine used by LibreOffice and Firefox. Its C/C++ library adds native builds and Rust bindings. There is a documented Android integration and a third-party iOS port. Verify builds for our own targets. [Hunspell](https://github.com/hunspell/hunspell) · [Android example](https://wmkeyboard.github.io/development/building/#rebuilding-the-hunspell-library) · [iOS port](https://github.com/pichak/hunspell-ios) |
| Nuspell | Supports Hunspell dictionaries and complex compounds. It uses C++ and ICU, which add build and distribution work on each target. [Nuspell](https://github.com/nuspell/nuspell) |
| Divvunspell | Rust engine with documented Windows, Linux, Android and iOS support. It takes HFST archives, so language-pack availability must be checked separately from the Hunspell dictionary collection. [Divvunspell](https://github.com/divvun/divvunspell) |
| ZSpell | Rust engine that accepts the Hunspell format. Its upstream marks suggestions as a work in progress and compound handling as unavailable. [ZSpell](https://github.com/pluots/zspell#feature-status) |

Use the same pinned dictionary pairs for `pt-BR`, `pt-PT` and `en-US` in
both engines, and include `eo` if its dictionary meets the distribution
requirements. Compare recognition of accented and hyphenated words, false
positives, the ordering of useful suggestions, and time and memory to load
and check dictionaries. Verify the license for each dictionary separately.
Build the engine for Windows, Linux and mobile ARM64 targets and run smoke
tests on the shipped mobile clients once available. Keep the spelling logic
independent of egui. Kotlin or Swift clients could use generated bindings if
that matches the future client design. [UniFFI guide](https://mozilla.github.io/uniffi-rs/latest/)

The Resend decision is confirmed. The email design below still applies.

## Desktop spellcheck

**Start with the Windows Spell Checking API.** The release workflow packages the Windows desktop and a Linux server. Use the OS checker from the egui editor for the user's selected writing language. `ISpellCheckerFactory::IsSupported` can check a BCP 47 tag before checker creation, and Windows selects the user's preferred provider for that tag. Keep the editor usable when the requested language is unavailable, including when an Esperanto checker cannot be found. Display the provider's suggestions in the editor and apply a replacement only on request. Keep checks local to the desktop and off the render path. Test spelling-error range mapping with accented text, supplementary Unicode characters and a concurrent edit before applying a suggestion. The Windows input is UTF-16 and the returned error position refers to the checked text. [Release workflow](../../.github/workflows/release.yml) · [Microsoft checker factory](https://learn.microsoft.com/en-us/windows/win32/api/spellcheck/nf-spellcheck-ispellcheckerfactory-createspellchecker) · [Microsoft checking API](https://learn.microsoft.com/en-us/windows/win32/api/spellcheck/nf-spellcheck-ispellchecker-check) · [Microsoft error positions](https://learn.microsoft.com/en-us/windows/win32/api/spellcheck/nf-spellcheck-ispellingerror-get_startindex) · [Windows string encoding](https://learn.microsoft.com/en-us/windows/win32/learnwin32/working-with-strings)

| Option | Integration and distribution |
| --- | --- |
| Native OS checkers | Windows supplies a local COM API and the available providers and languages vary by installation. macOS has its own AppKit `NSSpellChecker`. On Linux, Enchant can select from installed backends such as Hunspell or Aspell, adding a system package and backend configuration. Use this route when OS dictionaries and preferences are important. [Windows checker factory](https://learn.microsoft.com/en-us/windows/win32/api/spellcheck/nf-spellcheck-ispellcheckerfactory-createspellchecker) · [Apple AppKit](https://developer.apple.com/documentation/appkit/nsspellchecker) · [Enchant](https://github.com/rrthomas/enchant) |
| Hunspell | Native engine with C/C++ APIs and a CLI. Its engine license offers MPL 1.1, GPL 2 or later, or LGPL 2.1 or later. Shipping the native engine requires packaging the runtime and dictionaries. For consistent offline behavior across desktops, first evaluate Spellbook, a Rust implementation of the same `.aff`/`.dic` format under MPL 2.0. Its upstream describes it as alpha and flags limitations with complex compounding, so qualify the chosen dictionaries and suggestions before shipping. [Hunspell](https://github.com/hunspell/hunspell) · [Hunspell license](https://github.com/hunspell/hunspell/blob/master/license.hunspell) · [Spellbook](https://github.com/helix-editor/spellbook) |
| GNU Aspell | LGPL 2.1 engine with a native library, a CLI and separate dictionary packages. The project points Windows users to MSYS2 and marks its older Windows port as unmaintained. It can serve as an Enchant backend or suit an operator-managed installation with existing Aspell dictionaries. For this desktop release it adds a native packaging problem without supplying the Hunspell dictionary format. [Aspell project](https://aspell.sourceforge.net/) · [Aspell source](https://github.com/GNUAspell/aspell) · [Enchant](https://github.com/rrthomas/enchant) |

**Choose and license dictionaries individually if portable coverage becomes a requirement.** LibreOffice has a SCOWL-derived `en_US` pair with permissive upstream notices and a BSD-licensed affix file, a VERO `pt_BR` pair whose README names LGPL v3 and MPL, and an `eo` pair accompanied by a GPL v3 license file. Pin the exact files, keep their notices and verify redistribution terms before packaging. A local dictionary import can provide coverage while bundled packs are evaluated. [US English notices](https://github.com/LibreOffice/dictionaries/blob/master/en/README_en_US.txt) · [VERO notice](https://github.com/LibreOffice/dictionaries/blob/master/pt_BR/README_en.txt) · [Esperanto dictionary files](https://github.com/LibreOffice/dictionaries/tree/master/eo) · [Esperanto package license](https://raw.githubusercontent.com/LibreOffice/dictionaries/master/eo/license-en.txt)

## Email digests

**Keep Resend as the first delivery provider and put digest scheduling in the server.** The current opt-in Resend path sends mention and reply alerts over HTTPS from a bounded in-memory queue. It rechecks opt-in and page access before sending. Keep the same provider credentials and verified sender domain. Resend can send a precomposed message at a future time up to 30 days ahead. The server needs to decide whose digest is due, which workspace events belong in it and what the recipient may still see. Submit the rendered message when the server determines it is due so the content reflects the latest eligible activity. [Current email worker](../../src/server/email_notifications.rs) · [Personal settings spec](../../spec/spec-0184-personal-settings.md) · [Resend scheduling](https://resend.com/docs/dashboard/emails/schedule-email) · [Resend domain verification](https://resend.com/docs/dashboard/domains/introduction)

Use a durable delivery job per recipient and digest window. Persist the event boundary, due time and delivery state. Claim due jobs atomically so concurrent workers avoid sending the same window. Recheck opt-in, address and page permissions at send time, and keep document text out of the mail body by default. Record the provider's message ID on acceptance and retry transient failures with a stable idempotency key and identical payload. Resend's deduplication window is 24 hours. Treat sends with an unknown outcome beyond that window as needing reconciliation before retrying. Define the digest cadence and time zone as workspace or account preferences. [Resend send endpoint](https://resend.com/docs/api-reference/emails/send-email) · [Resend idempotency](https://resend.com/docs/dashboard/emails/idempotency-keys)

**Add authenticated SMTP if operators need provider choice.** It can support an existing relay, Amazon SES, Postmark or Resend through the same server-side sending interface. Keep the durable jobs and scheduling logic reusable across transports. Provider-specific deduplication and delivery reporting vary, so record what each adapter can confirm. [Amazon SES SMTP](https://docs.aws.amazon.com/ses/latest/dg/send-email-smtp.html) · [Postmark SMTP](https://www.postmarkapp.com/developer/user-guide/send-email-with-smtp) · [Resend SMTP](https://resend.com/docs/send-with-smtp)
