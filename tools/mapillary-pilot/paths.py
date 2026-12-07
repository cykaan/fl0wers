"""Where the pilot scripts read and write. Set these environment variables to your own
folders (defaults are relative to the current folder):

  FL0WERS_PILOT_DIR   working folder for results          (default: ./pilot)
  FL0WERS_PANO_DIR    downloaded panoramas, <image id>.jpg (default: ./pano)
  FL0WERS_PANO_META   panorama metadata JSON from Mapillary (default: ./pano_meta.json)
  FL0WERS_MODELS_DIR  detector weights (research only)     (default: ./models)
  FL0WERS_TRAIN_DIR   detector training data/runs          (default: ./train)
  FL0WERS_EVAL_DIR    hand-counted evaluation walls        (default: ./eval)
  MAPILLARY_TOKEN_FILE  file holding your Mapillary token (never commit it)
"""
import os

PILOT = os.environ.get('FL0WERS_PILOT_DIR', 'pilot')
PANO = os.environ.get('FL0WERS_PANO_DIR', 'pano')
META = os.environ.get('FL0WERS_PANO_META', 'pano_meta.json')
MODELS = os.environ.get('FL0WERS_MODELS_DIR', 'models')
TRAIN = os.environ.get('FL0WERS_TRAIN_DIR', 'train')
EVAL = os.environ.get('FL0WERS_EVAL_DIR', 'eval')
TOKEN_FILE = os.environ.get('MAPILLARY_TOKEN_FILE', os.path.expanduser('~/.config/fl0wers/mapillary_token'))
SCRIPTS = os.path.dirname(os.path.abspath(__file__))


def p(*parts):
    """A path inside the pilot working folder."""
    return os.path.join(PILOT, *parts)
