# CAD image: build123d on Open CASCADE. x86_64 only, lib3mf has no other Linux wheel.
FROM python:3.13-slim-trixie@sha256:608ead88b4be5e5f73e861b3fc7cc07076c9565a907051140a252e4d7be36534

# The Open CASCADE wheel loads X11, expat and libGL at import without bundling them. The libGL
# packages are unpacked rather than installed: their dependencies pull Mesa and LLVM, for a
# viewer that is never opened.
RUN apt-get update && apt-get install -y --no-install-recommends libexpat1 libx11-6 \
    && mkdir /tmp/gl && cd /tmp/gl && apt-get download libgl1 libglvnd0 libglx0 \
    && for deb in *.deb; do dpkg -x "$deb" /; done && ldconfig \
    && rm -rf /tmp/gl /var/lib/apt/lists/*

COPY requirements.txt /tmp/requirements.txt
RUN pip install --no-cache-dir --require-hashes --only-binary :all: -r /tmp/requirements.txt \
    && rm /tmp/requirements.txt
