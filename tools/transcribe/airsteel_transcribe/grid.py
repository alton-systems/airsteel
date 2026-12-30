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
        """The step of each time, counted from the first one, and a function
        that places any other time on the same grid.

        A recording doesn't say where its beat is. The grid goes where all the
        times together fit it best, not where the first happens to be: one
        late note doesn't move the others.
        """
        turns = np.exp(2j * np.pi * np.asarray(times) / self.step)
        offset = np.angle(turns.sum()) / (2 * np.pi) * self.step
        first = round((min(times) - offset) / self.step)

        def step_of(time):
            return round((time - offset) / self.step) - first

        return [step_of(time) for time in times], step_of

    def bars(self, steps):
        """How many bars `steps` need."""
        return -(-steps // self.steps_per_bar)
