# N-Section Spline Fitting Implementation Plan

## Completed ✓
1. **models.py** - Data structures updated
   - `AirfoilData`: Changed from `upper_surface`/`lower_surface` to `sections`, `junction_indices`, `num_sections`
   - `SplineConfig`: Added `num_sections` parameter with validation
   - `FitResult`: Changed from `upper_control_points`/`lower_control_points` to `section_control_points: List[PointList]`
   - `ContinuityMode`: Updated docstrings to refer to junctions generally

2. **geometry.py** - Section splitting implemented
   - Added `split_into_sections(coords, n)` with equal arc-length division logic
   - Modified `split_at_leading_edge()` to wrap split_into_sections(n=2)
   - Updated `create_airfoil_data()` to accept `num_sections` parameter

## Remaining Work

### 3. optimization.py (COMPLEX - Core Algorithm Changes)

#### 3.1 New Function: `construct_control_points_n()`
```python
def construct_control_points_n(
    variables: np.ndarray,
    config: SplineConfig,
    sections: List[PointList],  # n sections
    junction_points: List[Point2D],  # n-1 junctions (or computed)
) -> List[PointList]:
    """
    Generalized control point construction for n sections.
    
    Variable layout:
    - For n=1 (no junctions): [section_0_free_points...]
    - For n>=2: [section_0_free, section_1_free, ..., junction_0_params, junction_1_params, ...]
    
    Each junction has constraint parameters based on ContinuityMode:
    - G0: 1 point (junction position if not fixed)
    - G1: 3 vars (theta, s_before, s_after) - tangent angle + magnitudes
    - G2: 6 vars (D1x, D1y, D2x, D2y, lambda, mu) - derivatives + reparam
    - G3: 9 vars (D1x, D1y, D2x, D2y, D3x, D3y, lambda, mu, nu)
    
    Returns:
        List of n control point lists, one per section
    """
```

**Implementation steps:**
1. Extract free control points for each section from variables
2. For each junction (n-1 times):
   - Extract constraint parameters from variables
   - Compute constrained control points on both sides of junction using same logic as current G0/G1/G2/G3
   - Apply to adjacent sections
3. Add endpoint control points (airfoil start/end)
4. Return list of n control point arrays

**Key changes from current:**
- Loop over n-1 junctions instead of hardcoded LE
- Each section i has endpoint at section[i][-1] which must match section[i+1][0] (junction)
- For n=1, no junctions, just free points + endpoints

#### 3.2 Update `_objective_function()`
```python
def _objective_function(
    variables: np.ndarray,
    config: SplineConfig,
    opt_config: OptimizationConfig,
    sections: List[PointList],  # Changed from upper/lower
    t_params: List[List[float]],  # n lists of parameters
    fairness_weights: FairnessWeights,
) -> float:
```

**Changes:**
- Accept `sections` and `t_params` as lists of n elements
- Call `construct_control_points_n()` → returns List[PointList]
- Build n `BSplineCurve2D` objects
- Compute error for each section, average: `data_error = mean([error_i for i in sections])`
- Call updated `compute_fairness_penalty()` with list of curves
- Return `data_error + fairness_penalty`

#### 3.3 Update `generate_initial_guess()`
```python
def generate_initial_guess(
    config: SplineConfig,
    sections: List[PointList],  # n sections
    t_params: List[List[float]],
    bounds: Sequence[Bounds],
) -> np.ndarray:
```

**Changes:**
- Sample points along each section's polyline
- Pack into flat array matching variable layout
- Initialize junction constraint parameters (tangent angles, etc.)

#### 3.4 Update `compute_optimization_bounds()`  (in geometry.py)
Already done - bounds work per-variable, just need to generate correct count

#### 3.5 Update `fit_airfoil()`
```python
def fit_airfoil(
    airfoil: AirfoilData,  # Now contains .sections
    config: SplineConfig,  # Now has .num_sections
    opt_config: OptimizationConfig,
    fairness_weights: FairnessWeights,
    progress_callback: Optional[Callable[[str], None]] = None,
    cancel_check: Optional[Callable[[], bool]] = None,
) -> Optional[FitResult]:
```

**Changes:**
- Extract `airfoil.sections` instead of `upper_surface`/`lower_surface`
- Compute `t_params` for each section: `[compute_arc_length_parameters(sec) for sec in sections]`
- Pass sections and t_params to objective function
- Return `FitResult(section_control_points=[...], ...)`

### 4. fairness.py

#### 4.1 Update `compute_fairness_penalty()`
```python
def compute_fairness_penalty(
    section_control_points: List[PointList],  # n sections
    section_curves: List[BSplineCurve2D],  # n curves
    weights: FairnessWeights,
) -> float:
```

**Changes:**
- Loop over n sections instead of hardcoded upper/lower
- Compute metrics for each section
- Average: `penalty = mean([compute_single_section_fairness(cp, curve, weights) for ...])`
- Return averaged penalty

### 5. ui.py (Many scattered changes)

#### 5.1 Add section count spinbox to configuration panel
```python
# In _create_config_group():
self.num_sections_spinbox = QSpinBox()
self.num_sections_spinbox.setRange(1, 10)  # Allow 1-10 sections
self.num_sections_spinbox.setValue(2)  # Default to current behavior
self.num_sections_spinbox.setToolTip("Number of curve sections (1=single wrap, 2=upper/lower)")
config_layout.addRow("Sections:", self.num_sections_spinbox)
```

#### 5.2 Update `_load_airfoil()`
```python
def _load_airfoil(self, filepath: str) -> None:
    # ...existing parsing...
    num_sections = self.num_sections_spinbox.value()
    self._airfoil = create_airfoil_data(coords, num_sections=num_sections, ...)
```

#### 5.3 Update `_plot_airfoil()`
```python
def _plot_airfoil(self) -> None:
    if not self._airfoil:
        return
    
    # Plot each section with different color
    colors = [self.Colors.UPPER, self.Colors.LOWER, QColor(100, 200, 100), ...]  # Extend palette
    for i, section in enumerate(self._airfoil.sections):
        x = [p[0] for p in section]
        y = [p[1] for p in section]
        self.data_plot.plot(x, y, pen=mkPen(colors[i % len(colors)], width=2))
```

#### 5.4 Update `_plot_fitted_curve()`
```python
def _plot_fitted_curve(self) -> None:
    if not self._fit_result:
        return
    
    for i, ctrl_pts in enumerate(self._fit_result.section_control_points):
        curve = BSplineCurve2D(self._fit_result.degree, ctrl_pts)
        # Sample and plot
        t_vals = np.linspace(0, 1, 500)
        x, y = curve.evaluate_array(t_vals)
        self.data_plot.plot(x, y, pen=mkPen(self.Colors.FITTED, width=2))
```

#### 5.5 Update `_plot_control_points()`
```python
def _plot_control_points(self) -> None:
    if not self._fit_result:
        return
    
    for ctrl_pts in self._fit_result.section_control_points:
        x = [p[0] for p in ctrl_pts]
        y = [p[1] for p in ctrl_pts]
        self.data_plot.plot(x, y, pen=mkPen(self.Colors.CONTROL_POLYGON, width=1), symbol='o')
```

#### 5.6 Update status bar messages
```python
def _update_status(self, message: str) -> None:
    if self._airfoil:
        n = self._airfoil.num_sections
        pts_per_section = [len(sec) for sec in self._airfoil.sections]
        msg = f"{self._airfoil.name} | {n} sections | {pts_per_section} points | {message}"
        self.status_bar.showMessage(msg)
```

### 6. io.py

#### 6.1 Update `write_fitted_coordinates()`
```python
def write_fitted_coordinates(
    filepath: str,
    result: FitResult,  # Now has section_control_points
    degree: int,
    num_sample_points: int = 200,
    name: str = "",
) -> None:
    """
    Export fitted spline as coordinate points.
    
    Samples all n sections and concatenates them, skipping duplicate junction points.
    """
    all_coords = []
    
    for i, ctrl_pts in enumerate(result.section_control_points):
        curve = BSplineCurve2D(degree, ctrl_pts)
        t_vals = np.linspace(0, 1, num_sample_points // len(result.section_control_points))
        x, y = curve.evaluate_array(t_vals)
        section_coords = list(zip(x, y))
        
        # Skip first point if not the first section (avoid duplicate junctions)
        if i > 0:
            section_coords = section_coords[1:]
        
        all_coords.extend(section_coords)
    
    # Write to file in Selig format
    _write_coordinates(filepath, all_coords, name)
```

#### 6.2 Update `parse_airfoil_file()`
```python
# This function returns raw coordinates - no changes needed to parser itself
# But update call sites to pass num_sections to create_airfoil_data()
```

### 7. tests/test_spline.py

#### 7.1 Add n-section tests
```python
def test_split_into_sections_n1():
    """Test n=1: single wrap-around curve."""
    coords = [(1, 0), (0.5, 0.1), (0, 0), (0.5, -0.1), (1, 0)]
    sections, junctions = split_into_sections(coords, num_sections=1)
    assert len(sections) == 1
    assert len(junctions) == 0
    assert sections[0] == tuple(coords)

def test_split_into_sections_n2():
    """Test n=2: upper/lower split at LE."""
    # ... existing logic, verify it matches split_at_leading_edge()

def test_split_into_sections_n3():
    """Test n=3: three equal arc-length sections."""
    coords = generate_airfoil_coords(200)
    sections, junctions = split_into_sections(coords, num_sections=3)
    assert len(sections) == 3
    assert len(junctions) == 2
    # Verify junction points match between adjacent sections
    assert sections[0][-1] == sections[1][0]
    assert sections[1][-1] == sections[2][0]

def test_fit_airfoil_n_sections():
    """Test full fitting pipeline with different n values."""
    for n in [1, 2, 3, 4]:
        airfoil = create_test_airfoil(num_sections=n)
        config = SplineConfig(num_sections=n, ...)
        result = fit_airfoil(airfoil, config, ...)
        assert len(result.section_control_points) == n
```

## Migration Strategy

1. ✓ **Phase 1: Data models** (DONE)
   - Update dataclasses, enums
   - No behavioral changes yet

2. ✓ **Phase 2: Geometry splitting** (DONE)
   - Implement split_into_sections()
   - Keep split_at_leading_edge() as wrapper

3. **Phase 3: Core optimization** (IN PROGRESS - Need to continue)
   - Add construct_control_points_n()
   - Update _objective_function, fit_airfoil
   - Test with n=2 to ensure backward compatibility

4. **Phase 4: Fairness**
   - Update compute_fairness_penalty() to loop over sections

5. **Phase 5: UI**
   - Add section count control
   - Update all plotting functions
   - Test visual output

6. **Phase 6: I/O**
   - Update export functions
   - Test file I/O with various n

7. **Phase 7: Tests**
   - Add comprehensive test coverage
   - Verify n=1, n=2, n>2 cases

## Testing Checklist

- [ ] n=1: Single wrap-around spline
- [ ] n=2: Traditional upper/lower (backward compatibility)
- [ ] n=3: Three sections with equal arc-length junctions
- [ ] n>3: Multiple sections
- [ ] All continuity modes (G0/G1/G2/G3) work with n sections
- [ ] Export/import round-trips correctly
- [ ] UI displays all sections with distinguishable colors
- [ ] Performance: Does n>2 cause significant slowdown?

## Open Questions Resolved
- ✓ Junction placement: Equal arc-length divisions
- ✓ Continuity mode: One global mode applied at all junctions
- ✓ Backward compatibility: No, migrate fully to indexed sections

## Notes
- Junction indices should be stored in AirfoilData for reference
- For n=1, no junctions, so optimization is simpler (no constraint parameters)
- Color palette in UI needs to support >2 sections (cycle through colors)
