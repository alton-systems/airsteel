# SPDX-License-Identifier: GPL-3.0-or-later
"""Invents a voice from a description, to be a target: nobody's, so nobody has
to be asked for it. With MOSS-VoiceGenerator, whose code and weights are
Apache-2.0; its code is run from the files that models.json pins."""

import gc

import numpy as np

from . import Problem, audio, models

MODELS = ["moss-voice-generator", "moss-audio-tokenizer"]
RATE = 24000
TEXT = (
    "Oh, the river runs along the hill, and all the morning I am still. I hold the note, "
    "I let it go, and hear it answer, soft and low. La, la, la, over the water, slowly, "
    "slowly, home again. Oh, the evening comes along the shore, and I will sing for you "
    "once more."
)


def invent(description, text, seed, device=None):
    """The sound of the voice saying the text, its rate, and where it ran."""
    import torch
    import transformers
    from transformers.dynamic_module_utils import get_class_from_dynamic_module

    transformers.utils.logging.set_verbosity_error()
    transformers.utils.logging.disable_progress_bar()
    device = device or ("cuda" if torch.cuda.is_available() else "cpu")
    speaker, codec = (models.get(name) for name in MODELS)
    theirs = {"trust_remote_code": True}
    # Its own way to load it brings the codec too: the two don't fit in 6 GB.
    Processor = get_class_from_dynamic_module("processing_moss_tts.MossTTSDelayProcessor", speaker)
    processor = Processor(
        tokenizer=transformers.AutoTokenizer.from_pretrained(speaker, **theirs),
        model_config=transformers.AutoConfig.from_pretrained(speaker, **theirs),
        normalize_inputs=True,
    )
    asked = processor(
        [[processor.build_user_message(text=text, instruction=description)]], mode="generation"
    )
    kind = torch.bfloat16 if device == "cuda" else torch.float32
    model = transformers.AutoModel.from_pretrained(
        speaker, attn_implementation="sdpa", dtype=kind, **theirs
    )
    model = model.to(device).eval()
    torch.manual_seed(seed)
    with torch.no_grad():
        said = model.generate(
            input_ids=asked["input_ids"].to(device),
            attention_mask=asked["attention_mask"].to(device),
        )
    del model
    gc.collect()
    torch.cuda.empty_cache()
    codec = transformers.AutoModel.from_pretrained(codec, **theirs).eval()
    codec.encoder = torch.nn.ModuleList()  # half of it, that only listens
    processor.audio_tokenizer = codec.to(device)
    with torch.no_grad():
        messages = processor.decode(said)
    heard = messages[0].audio_codes_list if messages and messages[0] else []
    if not heard:
        raise Problem("the model said nothing: try another --seed, or other words")
    sound = heard[0].float().cpu().numpy()
    return sound * audio.PEAK / max(np.abs(sound).max(), 1e-9), RATE, device
