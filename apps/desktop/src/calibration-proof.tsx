import { createRoot } from "react-dom/client";
import { calibrateCadByKnownLength } from "./cad/calibrateCadByKnownLength";
import { CadCalibrationProof } from "./components/CadCalibrationProof";

createRoot(document.getElementById("root")!).render(<CadCalibrationProof stage={calibrateCadByKnownLength}/>);
