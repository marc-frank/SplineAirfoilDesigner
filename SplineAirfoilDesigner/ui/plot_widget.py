"""
Plot widget module for SplineAirfoilDesigner, using PyQtGraph.

This module contains the PlotWidget class which provides the central plotting area
for visualizing airfoils, control points, and reference data.
"""

import os
import numpy as np
import pyqtgraph as pg
from PyQt5.QtWidgets import QWidget, QVBoxLayout, QMenu, QMessageBox, QApplication
from PyQt5.QtCore import Qt, pyqtSignal, QPoint
from PyQt5.QtGui import QPixmap, QColor

# Import spline utilities
try:
    # First try importing from the new modular structure
    from utils.spline import evaluate_bspline
except ImportError:
    # During transition, we might need to import from the original location
    try:
        from geomdl import BSpline, utilities
        
        def evaluate_bspline(control_x, control_y, num_points=200, degree=3):
            """
            Evaluate a B-spline curve based on control points using geomdl
            
            Parameters:
            control_x, control_y: arrays of control point coordinates
            num_points: number of points to generate for the curve
            degree: degree of the B-spline curve (default: 3 for cubic)
            
            Returns:
            curve_x, curve_y: arrays of curve point coordinates
            """
            # Check if we have enough control points for the specified degree
            if (len(control_x) <= degree):
                # Not enough control points, just use straight lines
                return control_x, control_y
            
            try:
                # Create a BSpline curve instance
                curve = BSpline.Curve()
                
                # Set degree
                curve.degree = degree
                
                # Create control points array from x and y coordinates
                control_points = [[control_x[i], control_y[i], 0.0] for i in range(len(control_x))]
                curve.ctrlpts = control_points
                
                # Use uniform knot vector based on degree and control points
                curve.knotvector = utilities.generate_knot_vector(curve.degree, len(curve.ctrlpts))
                
                # Set evaluation delta (parameter step size)
                curve.delta = 1.0 / (num_points - 1)
                
                # Evaluate curve
                curve.evaluate()
                
                # Extract curve points
                curve_points = curve.evalpts
                curve_x = [pt[0] for pt in curve_points]
                curve_y = [pt[1] for pt in curve_points]
                
                return curve_x, curve_y
            except Exception as e:
                print(f"Error evaluating B-spline using geomdl: {e}")
                # Fallback to linear interpolation
                return control_x, control_y
    except ImportError:
        # If geomdl is not available, define a simple fallback
        def evaluate_bspline(control_x, control_y, num_points=200, degree=3):
            """Simple fallback implementation of B-spline evaluation using linear interpolation"""
            import numpy as np
            
            # If we don't have enough points for even a linear representation, return the control points
            if len(control_x) < 2:
                return control_x, control_y
                
            # For simplicity, we'll just do linear interpolation
            # Create parameter values
            t = np.linspace(0, 1, num_points)
            
            # Linear interpolation between control points
            curve_x = np.interp(t, np.linspace(0, 1, len(control_x)), control_x)
            curve_y = np.interp(t, np.linspace(0, 1, len(control_y)), control_y)
            
            return curve_x, curve_y

class PlotWidget(pg.PlotWidget):
    """Widget for plotting airfoils using PyQtGraph."""
    
    # Signal emitted when a control point is changed (e.g., dragged)
    # Signature: airfoil_name, index, orig_x, orig_y, final_x, final_y
    control_point_changed = pyqtSignal(str, int, float, float, float, float)
    
    def __init__(self, parent=None):
        super().__init__(parent)

        self.plot_item = self.getPlotItem()
        self.plot_item.setAspectLocked(True) # Keep 1:1 aspect ratio
        self.plot_item.showGrid(x=True, y=True, alpha=0.3)
        # Re-enable default menu for now, can customize later
        # self.plot_item.setMenuEnabled(False) 
        self.plot_item.setMouseEnabled(x=True, y=True) # Enable default pan/zoom

        # Data storage
        self.airfoils = {}
        self.airfoil_visibility = {}
        # Store plot items (ScatterPlotItem, PlotDataItem) handles
        # Keys: airfoil_name -> dict { 'ref_item': pg.ScatterPlotItem, 'control_item': pg.ScatterPlotItem, 'curve_item': pg.PlotDataItem, 'polygon_item': pg.PlotDataItem }
        self.airfoil_plot_items = {}

        # Dragging state - simplified
        self._is_point_dragging = False
        self._drag_airfoil_name = None
        self._drag_point_index = -1
        self._drag_orig_pos = None # pg.Point
        self._drag_scatter_item = None # Reference to the item being dragged
        
        # Visualization options (add setters later if needed)
        self.show_reference_points = True
        self.show_control_points = True
        self.show_control_polygon = True
        # ... (other flags potentially needed for display options) ...

        # Apply initial theme (default is dark background)
        self.toggle_theme(False) # Assume default is light initially

    def update_plot(self, airfoils_data, visibility, is_optimizing=False):
        """Update the plot with the given airfoil data and visibility."""
        self.airfoils = airfoils_data
        self.airfoil_visibility = visibility

        # Remove items for airfoils no longer present
        current_item_names = list(self.airfoil_plot_items.keys())
        for name in current_item_names:
            if name not in airfoils_data:
                self._remove_airfoil_items(name)

        # Add or update items for each airfoil
        for name, data in airfoils_data.items():
            is_visible = visibility.get(name, False)
            self._update_or_create_airfoil_items(name, data, is_visible)

        # Auto-range might be needed if items change significantly
        # self.plot_item.autoRange()

    def _remove_airfoil_items(self, name):
        """Remove all plot items associated with an airfoil."""
        if name in self.airfoil_plot_items:
            items_dict = self.airfoil_plot_items[name]
            for item_key, item in items_dict.items():
                if item:
                    try:
                        self.plot_item.removeItem(item)
                    except Exception as e:
                        print(f"Error removing item {item_key} for {name}: {e}")
            del self.airfoil_plot_items[name]

    def _update_or_create_airfoil_items(self, name, data, is_visible):
        """Create or update plot items for a specific airfoil."""
        if name not in self.airfoil_plot_items:
            self.airfoil_plot_items[name] = {
                'ref_item': None, 
                'control_item': None, 
                'curve_item': None, 
                'polygon_item': None
            }
        
        items = self.airfoil_plot_items[name]
        needs_eval = False # Flag if curve needs recalculation

        # --- Reference Points --- 
        ref_x = data.get('ref_x')
        ref_y = data.get('ref_y')
        show_ref = is_visible and self.show_reference_points and ref_x is not None and len(ref_x) > 0
        if show_ref:
            if items['ref_item'] is None:
                items['ref_item'] = pg.ScatterPlotItem(size=4, pen=pg.mkPen(None), brush=pg.mkBrush(150, 150, 150, 150))
                self.plot_item.addItem(items['ref_item'])
            items['ref_item'].setData(x=ref_x, y=ref_y)
            items['ref_item'].setVisible(True)
        elif items['ref_item'] is not None:
            items['ref_item'].setVisible(False)

        # --- Control Points & Polygon ---
        control_x = data.get('control_x')
        control_y = data.get('control_y')
        show_ctrl = is_visible and self.show_control_points and control_x is not None and len(control_x) > 0
        
        # ScatterPlotItem for draggable points
        if show_ctrl:
            if items['control_item'] is None:
                items['control_item'] = pg.ScatterPlotItem(size=8, pen=pg.mkPen('k', width=1), brush=pg.mkBrush(200, 200, 200, 200), hoverable=True, hoverPen=pg.mkPen('r', width=2))
                # REMOVED sigClicked connection - will use mousePressEvent override
                # items['control_item'].sigClicked.connect(self._control_point_clicked)
                self.plot_item.addItem(items['control_item'])
            
            # Prepare data for scatter plot item (needs dict format)
            points_data = [{'pos': (control_x[i], control_y[i]), 'data': (name, i)} for i in range(len(control_x))]
            items['control_item'].setData(points_data)
            items['control_item'].setVisible(True)
            needs_eval = True # Control points might have changed, curve needs recalc
        elif items['control_item'] is not None:
            items['control_item'].setVisible(False)
            items['control_item'].clear() # Clear data to avoid old signal connections
        
        # PlotDataItem for control polygon
        show_poly = show_ctrl and self.show_control_polygon
        if show_poly:
            if items['polygon_item'] is None:
                items['polygon_item'] = pg.PlotDataItem(pen=pg.mkPen(color=(150, 150, 150), style=Qt.DashLine))
                self.plot_item.addItem(items['polygon_item'])
            items['polygon_item'].setData(x=control_x, y=control_y)
            items['polygon_item'].setVisible(True)
            needs_eval = True 
        elif items['polygon_item'] is not None:
            items['polygon_item'].setVisible(False)
            
        # --- B-spline Curve ---
        show_curve = is_visible and needs_eval
        if show_curve:
            if items['curve_item'] is None:
                items['curve_item'] = pg.PlotDataItem(pen=pg.mkPen(color='b', width=2))
                self.plot_item.addItem(items['curve_item'])
            try:
                # Ensure control points are numpy arrays for spline eval
                cx_np = np.array(control_x)
                cy_np = np.array(control_y)
                # --- Get degree from airfoil data --- 
                spline_degree = data.get('degree', 3) # Default to 3 if not found
                
                curve_x, curve_y = evaluate_bspline(cx_np, cy_np, degree=spline_degree)
                if len(curve_x) > 0:
                    items['curve_item'].setData(x=curve_x, y=curve_y)
                    items['curve_item'].setVisible(True)
                else:
                    items['curve_item'].setVisible(False)
            except Exception as e:
                print(f"Error evaluating spline for {name}: {e}")
                items['curve_item'].setVisible(False) 
        elif items['curve_item'] is not None:
            items['curve_item'].setVisible(False)

    # --- Dragging Logic (Now initiated by mousePressEvent) --- 
    # Removed _control_point_clicked method

    def _update_dependent_items(self, name, data):
        """Update curve and polygon items graphically when control points change."""
        items = self.airfoil_plot_items.get(name)
        if not items: return

        control_x = data.get('control_x')
        control_y = data.get('control_y')
        
        # Update Polygon
        if items['polygon_item'] is not None:
            if self.show_control_polygon and control_x is not None:
                 items['polygon_item'].setData(x=control_x, y=control_y)
                 items['polygon_item'].setVisible(True)
            else:
                 items['polygon_item'].setVisible(False)

        # Update Curve
        if items['curve_item'] is not None:
            try:
                if control_x is not None: # Need valid control points
                    cx_np = np.array(control_x)
                    cy_np = np.array(control_y)
                    # --- Get degree from airfoil data --- 
                    spline_degree = data.get('degree', 3) # Default to 3 if not found
                    
                    curve_x, curve_y = evaluate_bspline(cx_np, cy_np, degree=spline_degree)
                    if len(curve_x) > 0:
                        items['curve_item'].setData(x=curve_x, y=curve_y)
                        items['curve_item'].setVisible(True)
                    else:
                        items['curve_item'].setVisible(False)
                else:
                    items['curve_item'].setVisible(False)
            except Exception as e:
                print(f"Error evaluating spline for dependent update: {e}")
                items['curve_item'].setVisible(False) 

    # --- Event Overrides --- 
    def mousePressEvent(self, ev):
        print(f"mousePressEvent: Button={ev.button()}, Pos={ev.pos()}") # DEBUG
        accepted = False # Flag to track if we handled the event

        if ev.button() == Qt.LeftButton:
            # Map click position to view coordinates
            view_pos = self.plot_item.vb.mapSceneToView(ev.pos())
            click_x = view_pos.x()
            click_y = view_pos.y()
            print(f"  -> Left Press View Coords: X={click_x:.4f}, Y={click_y:.4f}") # DEBUG

            closest_point_info = None
            min_dist_sq = float('inf') 
            click_tolerance_sq = (0.02)**2 # Tolerance in data coordinates squared

            # Find closest visible control point
            for name, is_visible in self.airfoil_visibility.items():
                if not is_visible: continue
                items = self.airfoil_plot_items.get(name)
                if not items or items.get('control_item') is None: continue
                
                airfoil_data = self.airfoils.get(name, {})
                if 'control_x' in airfoil_data and 'control_y' in airfoil_data:
                    control_x = airfoil_data['control_x']
                    control_y = airfoil_data['control_y']
                if len(control_x) > 0:
                    for i in range(len(control_x)):
                        dist_sq = (control_x[i] - click_x)**2 + (control_y[i] - click_y)**2
                        if dist_sq < min_dist_sq:
                            min_dist_sq = dist_sq
                            # Store info about the closest point found *so far*
                            closest_point_info = {
                                'scatter_item': items['control_item'],
                                'name': name,
                                'index': i,
                                'orig_pos': pg.Point(control_x[i], control_y[i]),
                                'dist_sq': dist_sq
                            }
            
            # Check if the overall closest point is within tolerance
            if closest_point_info is not None and closest_point_info['dist_sq'] < click_tolerance_sq:
                print(f"  -> Starting point drag for {closest_point_info['name']} idx {closest_point_info['index']} (Dist^2={closest_point_info['dist_sq']:.6f})") # DEBUG
                            # Start dragging this point
                self._is_point_dragging = True
                self._drag_scatter_item = closest_point_info['scatter_item']
                self._drag_point_index = closest_point_info['index']
                self._drag_airfoil_name = closest_point_info['name']
                self._drag_orig_pos = closest_point_info['orig_pos'] 
                
                # Disable default panning/zooming during point drag
                self.plot_item.setMouseEnabled(x=False, y=False)
                accepted = True # We handled this event
            # else: # No close point found, allow default pan to start
                # print("  -> No close point, allowing default pan start.") # DEBUG
                # Pass event to super() below
        
        # If event wasn't handled (not a point drag start), pass to base class
        if not accepted:
            super().mousePressEvent(ev)

    def mouseMoveEvent(self, ev):
        # If dragging a control point, update its position
        if self._is_point_dragging:
            # Map mouse position to view coordinates
            view_pos = self.plot_item.vb.mapSceneToView(ev.pos())
            new_x = view_pos.x()
            new_y = view_pos.y()
            index = self._drag_point_index
            name = self._drag_airfoil_name
            
            airfoil_data = self.airfoils.get(name)
            # Ensure index is valid before updating data
            if airfoil_data and index >= 0 and index < len(airfoil_data.get('control_x', [])):
                # 1. Update internal data store
                airfoil_data['control_x'][index] = new_x
                airfoil_data['control_y'][index] = new_y

                # 2. Update the ScatterPlotItem graphically by regenerating its data
                control_x = airfoil_data['control_x']
                control_y = airfoil_data['control_y']
                points_data = [{'pos': (control_x[i], control_y[i]), 'data': (name, i)} for i in range(len(control_x))]
                # Use stored scatter item reference
                if self._drag_scatter_item:
                    self._drag_scatter_item.setData(points_data)
                
                # 3. Update associated curve and polygon graphically
                self._update_dependent_items(name, airfoil_data)
            ev.accept() # Consume the event
        else:
            # If not dragging a point, pass event to base class for default panning
            super().mouseMoveEvent(ev)

    def mouseReleaseEvent(self, ev):
        # If finishing a control point drag, finalize and emit signal
        if self._is_point_dragging and ev.button() == Qt.LeftButton:
            print("Left Mouse Release during point drag") # DEBUG
            
            # Store info locally before resetting state
            name = self._drag_airfoil_name
            index = self._drag_point_index
            orig_pos = self._drag_orig_pos
            orig_x = orig_pos.x() if orig_pos else 0.0
            orig_y = orig_pos.y() if orig_pos else 0.0

            # Get final position from current data store
            final_x = orig_x
            final_y = orig_y
            airfoil_data = self.airfoils.get(name)
            if airfoil_data:
                if index >= 0 and index < len(airfoil_data.get('control_x', [])):
                    final_x = airfoil_data['control_x'][index]
                if index >= 0 and index < len(airfoil_data.get('control_y', [])):
                    final_y = airfoil_data['control_y'][index]
            
            # Emit signal for undo/redo
            print(f"  -> Emitting control_point_changed: {name}, idx={index}, orig=({orig_x:.4f},{orig_y:.4f}), final=({final_x:.4f},{final_y:.4f})") # DEBUG
            self.control_point_changed.emit(name, index, orig_x, orig_y, final_x, final_y)

            # Reset drag state
            self._is_point_dragging = False
            self._drag_airfoil_name = None
            self._drag_point_index = -1
            self._drag_orig_pos = None
            self._drag_scatter_item = None
            
            # Re-enable default plot mouse handling AFTER drag is fully processed
            self.plot_item.setMouseEnabled(x=True, y=True)
            print("  -> Re-enabled plot mouse handling.") # DEBUG
            ev.accept() # Consume the event
        else:
            # If not ending a point drag, pass event to base class 
            # for default release actions (like ending pan/zoom)
            super().mouseReleaseEvent(ev)

    # --- Other Methods --- 
    def set_display_options(self, options):
        """Update display flags based on the options dictionary."""
        self.show_reference_points = options.get('show_reference_points', self.show_reference_points)
        self.show_control_points = options.get('show_control_points', self.show_control_points)
        self.show_control_polygon = options.get('show_control_polygon', self.show_control_polygon)
        # ... update other flags ...
        
        # Trigger a full replot to show/hide items correctly
        self.update_plot(dict(self.airfoils), dict(self.airfoil_visibility))

    def toggle_theme(self, use_dark_mode):
        """Adjust plot theme based on light/dark mode."""
        if use_dark_mode:
            self.setBackground('#333')
            # TODO: Set pen colors for grid, items if needed
        else:
            self.setBackground('w')
            # TODO: Set pen colors for grid, items if needed
        # No explicit redraw needed, background change triggers update

    def zoom_to_fit(self):
        """Zoom to fit all data in the plot."""
        self.plot_item.autoRange()
    
    def plot_airfoil(self, name, data, visible=True):
        global evaluate_bspline   # added to reference the module-level function
        # Clear previous plot for this airfoil if it exists
        if name in self.airfoil_plot_items:
            for element in self.airfoil_plot_items[name]:
                if self.airfoil_plot_items[name][element] is not None:  # Changed condition to avoid numpy array ambiguity
                    try:
                        self.airfoil_plot_items[name][element].remove()
                    except:
                        pass
        
        # Initialize plot elements dictionary for this airfoil
        self.airfoil_plot_items[name] = {
            'control_points': None,
            'control_line': None,
            'curve': None,
            'reference_points': None,
            'distance_lines': [],
            'curvature_plot': None,
            'thickness_plot': None,
            'camber_plot': None,
            'nose_radius': None
        }
        
        # If not visible, just return
        if not visible:
            self.plot_item.clear()
            return
        
        # Check for multi-segment representation
        has_segments = False
        segment_keys = []
        for i in range(1, 10):  # Check for up to 10 segments
            x_key = f'control_x_segment_{i}'
            y_key = f'control_y_segment_{i}'
            if x_key in data and y_key in data:
                has_segments = True
                segment_keys.append((x_key, y_key))
        
        if has_segments:
            # Plot each segment
            for i, (x_key, y_key) in enumerate(segment_keys):
                control_x = data[x_key]
                control_y = data[y_key]
                
                # Plot control points for this segment
                self.airfoil_plot_items[name][f'control_points_segment_{i+1}'] = self.plot_item.plot(
                    control_x, control_y, 
                    pen=pg.mkPen(color=f'C{i}', width=2), symbol='o', symbolSize=6, symbolBrush=pg.mkBrush(f'C{i}', 100))
                
                # Plot control line for this segment
                self.airfoil_plot_items[name][f'control_line_segment_{i+1}'] = self.plot_item.plot(
                    control_x, control_y, 
                    pen=pg.mkPen(color=f'C{i}', width=1, style=Qt.DashLine))
                
                # Evaluate B-spline curve for this segment
                curve_x, curve_y = evaluate_bspline(control_x, control_y)
                
                # Plot the curve for this segment
                self.airfoil_plot_items[name][f'curve_segment_{i+1}'] = self.plot_item.plot(
                    curve_x, curve_y, 
                    pen=pg.mkPen(color=f'C{i}', width=2))
        
        # Plot control points and curve (for continuous mode)
        elif 'control_x' in data and 'control_y' in data:
            control_x = data['control_x']
            control_y = data['control_y']
            
            # Ensure arrays have the same length
            if len(control_x) != len(control_y):
                print(f"Warning: control_x and control_y have different lengths for {name}. Adjusting...")
                min_length = min(len(control_x), len(control_y))
                control_x = control_x[:min_length]
                control_y = control_y[:min_length]
            
            # Plot control points
            self.airfoil_plot_items[name]['control_points'] = self.plot_item.plot(
                control_x, control_y, 
                pen=pg.mkPen('ro', width=2), symbol='o', symbolSize=6, symbolBrush=pg.mkBrush(255, 0, 0, 128))
            
            # Plot control line
            self.airfoil_plot_items[name]['control_line'] = self.plot_item.plot(
                control_x, control_y, 
                pen=pg.mkPen('r--', width=1))
            
            # Evaluate B-spline curve
            curve_x, curve_y = evaluate_bspline(control_x, control_y)
            
            # Plot the actual curve
            self.airfoil_plot_items[name]['curve'] = self.plot_item.plot(
                curve_x, curve_y, 
                pen=pg.mkPen('b-', width=2))
        
        # Separate upper/lower mode
        elif 'control_x_upper' in data and 'control_y_upper' in data and \
             'control_x_lower' in data and 'control_y_lower' in data:
            
            control_x_upper = data['control_x_upper']
            control_y_upper = data['control_y_upper']
            control_x_lower = data['control_x_lower']
            control_y_lower = data['control_y_lower']
            
            # Plot upper surface control points
            self.airfoil_plot_items[name]['control_points_upper'] = self.plot_item.plot(
                control_x_upper, control_y_upper, 
                pen=pg.mkPen('ro', width=2), symbol='o', symbolSize=6, symbolBrush=pg.mkBrush(255, 0, 0, 128))
            
            # Plot upper surface control line
            self.airfoil_plot_items[name]['control_line_upper'] = self.plot_item.plot(
                control_x_upper, control_y_upper, 
                pen=pg.mkPen('r--', width=1))
            
            # Plot lower surface control points
            self.airfoil_plot_items[name]['control_points_lower'] = self.plot_item.plot(
                control_x_lower, control_y_lower, 
                pen=pg.mkPen('ro', width=2), symbol='o', symbolSize=6, symbolBrush=pg.mkBrush(0, 0, 255, 128))
            
            # Plot lower surface control line
            self.airfoil_plot_items[name]['control_line_lower'] = self.plot_item.plot(
                control_x_lower, control_y_lower, 
                pen=pg.mkPen('r--', width=1))
            
            # Evaluate upper B-spline curve
            upper_x, upper_y = evaluate_bspline(control_x_upper, control_y_upper)
            
            # Evaluate lower B-spline curve
            lower_x, lower_y = evaluate_bspline(control_x_lower, control_y_lower)
            
            # Plot the upper surface curve
            self.airfoil_plot_items[name]['curve_upper'] = self.plot_item.plot(
                upper_x, upper_y, 
                pen=pg.mkPen('b-', width=2))
            
            # Plot the lower surface curve
            self.airfoil_plot_items[name]['curve_lower'] = self.plot_item.plot(
                lower_x, lower_y, 
                pen=pg.mkPen('b-', width=2))
        
        # Plot reference points if available
        if 'ref_x' in data and 'ref_y' in data and len(data['ref_x']) > 0:
            self.airfoil_plot_items[name]['reference_points'] = self.plot_item.plot(
                data['ref_x'], data['ref_y'], 
                pen=pg.mkPen('ko', width=1, size=2))
        
        # Plot distance lines if enabled
        if self.show_distance_lines and 'ref_x' in data and 'ref_y' in data and len(data['ref_x']) > 0:
            try:
                # Import utility functions
                from utils.spline import evaluate_bspline
                
                # Generate curve points
                curve_x, curve_y = evaluate_bspline(data['control_x'], data['control_y'], num_points=200)
                
                # Draw distance lines from reference points to nearest curve points
                distance_lines = []
                
                for i in range(len(data['ref_x'])):
                    # Find closest point on curve
                    min_dist = float('inf')
                    closest_idx = -1
                    
                    for j in range(len(curve_x)):
                        dist = (curve_x[j] - data['ref_x'][i])**2 + (curve_y[j] - data['ref_y'][i])**2
                        if dist < min_dist:
                            min_dist = dist
                            closest_idx = j
                    
                    if closest_idx >= 0:
                        # Draw a line from reference point to closest curve point
                        line = self.plot_item.plot(
                            [data['ref_x'][i], curve_x[closest_idx]],
                            [data['ref_y'][i], curve_y[closest_idx]],
                            pen=pg.mkPen('g', width=0.5))
                        distance_lines.append(line)
                
                self.airfoil_plot_items[name]['distance_lines'] = distance_lines
            except Exception as e:
                print(f"Error plotting distance lines: {e}")
        
        # Plot curvature if enabled
        if self.show_curvature and 'control_x' in data and 'control_y' in data:
            try:
                # Import utility functions
                from utils.spline import evaluate_bspline
                from scipy.interpolate import splprep, splev
                
                # Generate curve points
                curve_x, curve_y = evaluate_bspline(data['control_x'], data['control_y'], num_points=200)
                
                # Compute curvature using parametric spline 
                tck, u = splprep([curve_x, curve_y], s=0)
                
                # First and second derivatives
                dx_dt, dy_dt = splev(u, tck, der=1)
                d2x_dt2, d2y_dt2 = splev(u, tck, der=2)
                
                # Compute curvature
                curvature = (dx_dt * d2y_dt2 - dy_dt * d2x_dt2) / (dx_dt**2 + dy_dt**2)**(1.5)
                
                # Plot curvature
                # We'll offset it below the airfoil
                curv_offset = -0.2
                scale = 0.1 / (np.max(np.abs(curvature)) + 1e-10)
                curvature_plot = self.plot_item.plot(
                    curve_x, 
                    curv_offset + scale * curvature, 
                    pen=pg.mkPen('r', width=1.5))
                
                self.airfoil_plot_items[name]['curvature_plot'] = curvature_plot
            except Exception as e:
                print(f"Error plotting curvature: {e}")
        
        # Plot thickness distribution if enabled
        if self.show_thickness and 'control_x' in data and 'control_y' in data:
            try:
                # Import utility functions
                from models.airfoil_utils import calculate_thickness
                
                # Calculate thickness distribution
                x, thickness = calculate_thickness(data['control_x'], data['control_y'], num_points=100)
                
                # Plot thickness distribution
                # We'll offset it below the airfoil
                thick_offset = -0.3
                scale = 0.8  # Scale factor for visibility
                thickness_plot = self.plot_item.plot(
                    x, 
                    thick_offset + scale * thickness, 
                    pen=pg.mkPen('b', width=1.5))
                
                self.airfoil_plot_items[name]['thickness_plot'] = thickness_plot
            except Exception as e:
                print(f"Error plotting thickness: {e}")
        
        # Plot camber line if enabled
        if self.show_camber and 'control_x' in data and 'control_y' in data:
            try:
                # Import utility functions
                from models.airfoil_utils import calculate_camber_line
                
                # Calculate camber line
                x, camber = calculate_camber_line(data['control_x'], data['control_y'], num_points=100)
                
                # Plot camber line
                camber_plot = self.plot_item.plot(
                    x, 
                    camber,
                    pen=pg.mkPen('m', width=1.5))
                
                self.airfoil_plot_items[name]['camber_plot'] = camber_plot
            except Exception as e:
                print(f"Error plotting camber line: {e}")
        
        # Plot nose radius if enabled
        if self.show_nose_radius and 'control_x' in data and 'control_y' in data:
            try:
                # Find leading edge (minimum x value)
                le_idx = np.argmin(data['control_x'])
                le_x = data['control_x'][le_idx]
                le_y = data['control_y'][le_idx]
                
                # Estimate the radius of curvature at the leading edge
                # This is a simplified computation - a proper implementation would use the curvature formula
                # Use 3 points near the leading edge to estimate radius
                if le_idx > 0 and le_idx < len(data['control_x']) - 1:
                    x1, y1 = data['control_x'][le_idx-1], data['control_y'][le_idx-1]
                    x2, y2 = le_x, le_y
                    x3, y3 = data['control_x'][le_idx+1], data['control_y'][le_idx+1]
                    
                    # Determine radius using circle passing through 3 points
                    temp = x1*(y2-y3) - y1*(x2-x3) + x2*y3 - x3*y2
                    
                    if abs(temp) > 1e-10:  # Avoid division by near-zero
                        # Circle parameters
                        a = ((x1**2 + y1**2)*(y2-y3) + (x2**2 + y2**2)*(y3-y1) + (x3**2 + y3**2)*(y1-y2)) / (2*temp)
                        b = ((x1**2 + y1**2)*(x3-x2) + (x2**2 + y2**2)*(x1-x3) + (x3**2 + y3**2)*(x2-x1)) / (2*temp)
                        center_x = a
                        center_y = b
                        radius = np.sqrt((center_x - x1)**2 + (center_y - y1)**2)
                        
                        # Plot the circle at the leading edge
                        circle = pg.CircleROI(center=(center_x, center_y), radius=radius, pen=pg.mkPen('orange', width=2, style=Qt.DashLine))
                        self.plot_item.addItem(circle)
                        self.airfoil_plot_items[name]['nose_radius'] = circle
            except Exception as e:
                print(f"Error plotting nose radius: {e}")
        
        # Update axis limits to fit all data (ensure aspect ratio is maintained)
        self.plot_item.autoRange()
        
        # Update legend
        self.plot_item.legend.setVisible(True)

# Example usage (for testing)
if __name__ == '__main__':
    app = QApplication([])
    pg.setConfigOption('antialias', True)
    widget = PlotWidget()

    # Example data
    dummy_data = {
        'Default Airfoil': {
            'control_x': np.linspace(0, 1, 10),
            'control_y': np.sin(np.linspace(0, np.pi, 10)) * 0.1,
            'ref_x': np.linspace(0, 1, 50),
            'ref_y': np.sin(np.linspace(0, np.pi, 50)) * 0.12
        }
    }
    dummy_visibility = {'Default Airfoil': True}

    widget.update_plot(dummy_data, dummy_visibility)
    widget.show()
    app.exec_()
