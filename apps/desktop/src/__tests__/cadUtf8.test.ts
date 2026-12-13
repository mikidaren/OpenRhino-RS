import { expect, it } from 'vitest';
import { exportSceneToDxf } from '../cad/tomoCad';

it('signals UTF-8 only when an emitted DXF value needs it', () => {
  const scene = { curves: [], meshes: [] };
  const plain = exportSceneToDxf({ ...scene, layers: [{ name: 'AXES' }] });
  expect(plain).toContain('$ACADVER\n1\nAC1015\n');
  const named = exportSceneToDxf({ ...scene, layers: [{ name: '标注' }] });
  expect(named).toContain('$ACADVER\n1\nAC1021\n');
  expect(named).toContain('\n2\n标注\n');
  const text = exportSceneToDxf({ ...scene, annotations: [
    { id: 't', kind: 'text', value: '中柱 A1', height: 0.25, insertion: { x: 3.5, y: 2, z: 0.45 } },
  ] });
  expect(text).toContain('$ACADVER\n1\nAC1021\n');
  expect(text).toContain('\n1\n中柱 A1\n');
});
