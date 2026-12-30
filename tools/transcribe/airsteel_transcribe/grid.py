# SPDX-License-Identifier: GPL-3.0-or-later
"""From seconds to steps."""

import numpy as np


class Grid:
    """A bar of four beats, cut in `steps_per_bar`."""

    def __init__(self, bpm, steps_per_bar):
        self.bpm = bpm
        self.steps_per_bar = steps_per_bar
        self.step = 60 / bpm * 4 / steps_per_bar

    def place(self, times):
        """The step of each time, counted from the first one, and the second
        when that first step starts.

        A recording doesn't say where its beat is. The grid goes where all the
        times together fit it best, not where the first happens to be: one
        late note doesn't move the others.
        """
        turns = np.exp(2j * np.pi * np.asarray(times) / self.step)
        offset = np.angle(turns.sum()) / (2 * np.pi) * self.step
        start = offset + round((min(times) - offset) / self.step) * self.step
        return [self.step_of(time, start) for time in times], start

    def step_of(self, time, start):
        """The step nearest to a time, if the first is at `start`."""
        return round((time - start) / self.step)

    def bars(self, steps):
        """How many bars `steps` need."""
        return -(-steps // self.steps_per_bar)
