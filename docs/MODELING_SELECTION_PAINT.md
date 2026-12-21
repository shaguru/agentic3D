# Paint Selection

Paint selection is a continuous component-mode brush gesture. Hold the
primary mouse button and sweep over source vertices, edges, or faces. The
viewport samples the stroke and evaluates one swept brush region when the
button is released, so the gesture creates one undoable selection change.

The brush radius is a fixed 18 screen pixels in this first slice. Shift adds
the painted components to the existing selection and Ctrl subtracts them.
The selection-through preference controls whether occluded components are
included. Escape, focus loss, a camera or document revision change, and a
selection-mode change cancel the stroke without changing the scene.

Paint selection is deliberately session-local interaction state. It does not
alter mesh topology, object data, project digests, or saved files.
