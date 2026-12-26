"""Validate package manifests and packages generated from our CC0 test boards."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from jsonschema import Draft202012Validator

ROOT = Path(__file__).resolve().parents[2]
SCHEMA = ROOT / 'schemas/dutchman.parts-1.schema.json'
BOARD_DATA_SCHEMA = ROOT / 'schemas/dutchman.board-data-1.schema.json'
CC0 = 'Original test board made for Dutchman Electronics. Released under CC0 1.0'


def validator():
    schema = json.loads(SCHEMA.read_text(encoding='utf-8'))
    Draft202012Validator.check_schema(schema)
    return Draft202012Validator(schema)


def fixtures():
    for crate, suffix in [('altium-pcbdoc', '.PcbDoc'),
                          ('kicad-pcb', '.kicad_pcb'),
                          ('tscircuit-json', '.circuit.json'),
                          ('dutchman-electronics', '.kicad_pcb'),
                          ('dutchman-electronics', '.circuit.json')]:
        root = ROOT / 'crates' / crate / 'tests' / 'boards'
        boards = sorted(root.rglob('*' + suffix))
        if crate == 'dutchman-electronics':
            boards += sorted((root.parent / 'fixtures').rglob('*' + suffix))
        if not boards:
            raise ValueError(f'no fixtures in {root}')
        for board in boards:
            readmes = [board.with_suffix('.README.txt'),
                       board.with_name(board.name.removesuffix(suffix) + '.README.txt'),
                       board.parent / 'README.txt']
            if not any(p.is_file() and CC0 in p.read_text(encoding='utf-8')
                       for p in readmes):
                raise ValueError(f'fixture has no CC0 declaration: {board}')
            yield board


def board_data_validator():
    schema = json.loads(BOARD_DATA_SCHEMA.read_text(encoding='utf-8'))
    Draft202012Validator.check_schema(schema)
    return Draft202012Validator(schema)


def check_fixtures(binary):
    validate = validator()
    validate_board_data = board_data_validator()
    env = dict(os.environ, DUTCHMAN_ELECTRONICS_SYSTEM_FONTS='none',
               DUTCHMAN_ELECTRONICS_KICAD='none', DUTCHMAN_NO_DOWNLOADS='1')
    count = 0
    with tempfile.TemporaryDirectory(prefix='manifest-schema-') as scratch:
        for board in fixtures():
            for options in [[], ['--accept-overlay', 'laminate', '--copper', 'all'],
                            ['--accept-overlay', 'laminate', '--copper', 'all',
                             '--mask', 'flat', '--bodies', 'file']]:
                result = subprocess.run(
                    [str(binary), 'read', str(board), '--out', scratch, '--json', *options],
                    env=env, capture_output=True, text=True, timeout=300, check=False)
                if result.returncode:
                    raise ValueError(f'{board} {options}: {result.stderr}\n{result.stdout}')
                manifest = json.loads(result.stdout)
                validate.validate(manifest)
                saved = json.loads((Path(scratch) / 'manifest.json').read_text(encoding='utf-8'))
                assert saved == manifest, board
                if 'board_data' in manifest:
                    named = Path(scratch) / manifest['board_data']['file']
                    validate_board_data.validate(json.loads(named.read_text(encoding='utf-8')))
                for variant in manifest['variants']:
                    selected = subprocess.run(
                        [str(binary), 'read', str(board), '--out', scratch, '--json',
                         *options, '--variant', variant], env=env, capture_output=True,
                        text=True, timeout=300, check=True)
                    validate.validate(json.loads(selected.stdout))
                    count += 1
                count += 1
    print(f'Validated {count} fixture manifests')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    args = parser.parse_args()
    check_fixtures(args.binary.resolve())
