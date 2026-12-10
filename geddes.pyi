"""Load XRD patterns as two arrays: 2θ in degrees (``x``) and intensity (``y``)."""

import os
from collections.abc import Sequence
from typing import final

__all__ = ["Pattern", "__version__", "read", "read_bytes"]

__version__: str

@final
class Pattern:
    """One diffraction pattern. Extra file columns are not returned."""

    def __new__(cls, x: Sequence[float], y: Sequence[float]) -> Pattern:
        """Build a pattern from two sequences of finite numbers.

        Raises
        ------
        ValueError
            If the sequences differ in length or are empty, if a value is not
            finite, or if ``x`` does not strictly increase.
        """

    @property
    def x(self) -> list[float]:
        """Diffraction angle 2θ in degrees, strictly increasing."""

    @property
    def y(self) -> list[float]:
        """Intensity in the file's units (counts or counts per second)."""

def read(
    path: str | os.PathLike[str], *, index: int = 0, block: str | None = None
) -> Pattern:
    """Load one pattern from a file, detecting its format from the content
    before the file name's extension.

    Parameters
    ----------
    path
        The file to read.
    index
        Zero-based position of a scan, range or GSAS bank, in file order.
        Formats that hold one pattern accept only 0.
    block
        Case-sensitive substring of a powder CIF data block name. By default
        the first block with a profile is read.

    Returns
    -------
    Pattern
        The positions and intensities. Strictly descending positions are
        reversed together with their intensities.

    Raises
    ------
    OSError
        If the file cannot be read, such as ``FileNotFoundError`` when it does
        not exist, or if an archive member cannot be decompressed.
    ValueError
        If the content is not a pattern of a supported format, or ``index``
        or ``block`` selects a pattern the file does not have.
    """

def read_bytes(
    data: bytes, filename: str, *, index: int = 0, block: str | None = None
) -> Pattern:
    """Load one pattern from a file's complete contents.

    Parameters
    ----------
    data
        The file's complete contents.
    filename
        The file's name, a format hint where the content alone does not
        decide the format. No file is opened.
    index
        Zero-based position of a scan, range or GSAS bank, in file order.
        Formats that hold one pattern accept only 0.
    block
        Case-sensitive substring of a powder CIF data block name. By default
        the first block with a profile is read.

    Returns
    -------
    Pattern
        The positions and intensities. Strictly descending positions are
        reversed together with their intensities.

    Raises
    ------
    OSError
        If an archive member cannot be decompressed.
    ValueError
        If the content is not a pattern of a supported format, or ``index``
        or ``block`` selects a pattern the file does not have.
    """
