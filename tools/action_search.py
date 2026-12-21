"""Render offline action search from the editor's action mapping, preset files and registry."""
from collections import defaultdict
from html import escape
import json
from pathlib import Path
import re


def generate_action_search(registry, root: Path) -> str:
    profiles = json.loads((root / 'assets/keymaps/presets.json').read_text(encoding='utf-8'))
    actions = {e['name']: e for e in registry['entries'] if e['kind'] == 'native_action'}
    # Binding.action is a snake_case serialized Rust enum. Some variants have
    # distinct API names (e.g. Frame -> ui.frame_selected). Never guess aliases.
    source = (root / 'crates/ezee-app/src/keymap.rs').read_text(encoding='utf-8')
    mapping = {re.sub(r'(?<!^)(?=[A-Z])', '_', variant).lower(): api
               for variant, api in re.findall(r'Self::(\w+)\s*=>\s*"(ui\.\w+)"', source)}
    if set(mapping.values()) != set(actions) or len(mapping) != len(actions):
        raise ValueError('Native keymap action mapping and compiled registry differ')
    bindings = defaultdict(list)
    for profile in profiles:
        for b in profile['bindings']:
            api = mapping[b['action']]
            if not b['key']:
                continue
            chord = '+'.join([s.title() for s in ('ctrl', 'shift', 'alt') if b.get(s)] + [b['key']])
            scope = b.get('context')
            bindings[profile['name'], api].append(chord + (f' [{scope}]' if scope and scope != 'any' else ''))
    rows = []
    for api, action in sorted(actions.items(), key=lambda pair: pair[1]['label'].casefold()):
        doc = Path(action['docs'])
        if not doc.is_relative_to('docs') or not (root / doc).is_file():
            raise ValueError(f'Missing local manual for {api}: {doc}')
        link = escape(doc.relative_to('docs').as_posix(), quote=True)
        names = [f'<th scope="row"><a href="{link}">{escape(action["label"])}</a>'
                 f'<small>{escape(action["description"])}</small></th>', f'<td>{escape(action["context"])}</td>']
        for profile in profiles:
            shortcuts = bindings[profile['name'], api]
            names.append('<td>' + ('<br>'.join(escape(s) for s in shortcuts) if shortcuts else 'Unbound') + '</td>')
        names.append(f'<td><code>{escape(api)}</code></td>')
        rows.append('<tr>' + ''.join(names) + '</tr>')
    template = (root / 'tools/action_search_template.html').read_text(encoding='utf-8')
    return (template.replace('<!-- preset headings -->', ''.join(f'<th scope="col">{escape(p["name"])}</th>' for p in profiles))
            .replace('<!-- action rows -->', '\n'.join(rows)).replace('ACTION_COUNT', str(len(rows))))
