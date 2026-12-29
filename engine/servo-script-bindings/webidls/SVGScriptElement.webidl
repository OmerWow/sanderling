/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// Added for Sanderling. https://svgwg.org/svg2-draft/interact.html#InterfaceSVGScriptElement
// Scripts in drawings are not run. Pages ask for the interface to tell scripts from other elements.
[Exposed=Window]
interface SVGScriptElement : SVGElement {
};
