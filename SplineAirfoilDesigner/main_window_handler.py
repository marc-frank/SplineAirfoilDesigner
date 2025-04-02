"""
Main window handler module for SplineAirfoilDesigner.

This module contains handler classes that connect the UI to background processing
tasks like optimization. It uses QThreads to prevent UI freezing during long operations.
"""

import time
import numpy as np
from PyQt5.QtCore import QObject, pyqtSignal, QThread

class OptimizationThread(QThread):
    """Thread for running optimization in the background"""
    
    # Signals for progress updates and completion
    progress_update = pyqtSignal(dict)
    optimization_complete = pyqtSignal(dict)
    
    def __init__(self, optimizer, airfoil_data, settings):
        super().__init__()
        self.optimizer = optimizer
        self.airfoil_data = airfoil_data
        self.settings = settings
        
    def run(self):
        """Run the optimization process"""
        try:
            # Set up progress callback
            self.optimizer.set_progress_callback(self.on_progress)
            
            # Set up completion callback
            self.optimizer.set_callback(self.on_complete)
            
            # Run the optimization
            self.optimizer.optimize(self.airfoil_data, self.settings)
        except Exception as e:
            # Report error
            self.optimization_complete.emit({
                'success': False,
                'message': str(e),
                'time_elapsed': 0
            })
    
    def on_progress(self, progress_data):
        """Handle progress updates from the optimizer"""
        self.progress_update.emit(progress_data)
    
    def on_complete(self, result_data):
        """Handle optimization completion"""
        self.optimization_complete.emit(result_data)

class MainWindowHandler(QObject):
    """
    Handler class for connecting the MainWindow UI to the application logic
    """
    
    # Signals for UI updates
    airfoil_updated = pyqtSignal(str, dict)
    status_message = pyqtSignal(str)
    
    def __init__(self, main_window):
        super().__init__()
        self.main_window = main_window
        self.optimizer_thread = None
        
        # Connect signals from the UI
        self.connect_signals()
    
    def connect_signals(self):
        """Connect signals from the UI components"""
        # Connect optimizer signals
        try:
            self.main_window.control_tabs.optimizer_widget.optimization_started.connect(
                self.start_optimization
            )
            self.main_window.control_tabs.optimizer_widget.optimization_stopped.connect(
                self.stop_optimization
            )
        except Exception as e:
            print(f"Could not connect optimizer signals: {e}")
        
        # Connect objective function signals
        try:
            self.main_window.control_tabs.objective_function_widget.objective_function_changed.connect(
                self.on_objective_function_changed
            )
        except Exception as e:
            print(f"Could not connect objective function signals: {e}")
    
    def start_optimization(self, settings):
        """Start an optimization process with the current airfoil and settings"""
        # Check if we already have an optimization running
        if self.optimizer_thread and self.optimizer_thread.isRunning():
            self.status_message.emit("Optimization already running")
            return
        
        # Check if we have a current airfoil
        if not self.main_window.current_airfoil:
            self.status_message.emit("No airfoil selected for optimization")
            return
        
        # Get the current airfoil data
        airfoil_data = self.main_window.airfoils.get(self.main_window.current_airfoil, None)
        if not airfoil_data:
            self.status_message.emit("Current airfoil data not found")
            return
        
        # Create the optimizer
        try:
            from models.optimizer import Optimizer
            optimizer = Optimizer()
            
            # Set objective function settings from UI
            try:
                objective_settings = self.main_window.control_tabs.objective_function_widget.get_objective_settings()
                objective_type = self.main_window.control_tabs.objective_function_widget.get_objective_type()
                optimizer.set_objective_function(objective_type, objective_settings)
            except:
                # Use defaults if no objective function widget available
                optimizer.set_objective_function('distance', {
                    'restrict_range': True,
                    'range': 0.1,
                    'weight_leading_edge': True
                })
            
            # Create and start the optimization thread
            self.optimizer_thread = OptimizationThread(optimizer, airfoil_data, settings)
            self.optimizer_thread.progress_update.connect(self.on_optimization_progress)
            self.optimizer_thread.optimization_complete.connect(self.on_optimization_complete)
            self.optimizer_thread.start()
            
            self.status_message.emit(f"Started optimization of {self.main_window.current_airfoil}")
            
        except Exception as e:
            self.status_message.emit(f"Error starting optimization: {e}")
    
    def stop_optimization(self):
        """Stop the running optimization"""
        if self.optimizer_thread and self.optimizer_thread.isRunning():
            # Tell the optimizer to stop
            self.optimizer_thread.optimizer.stop()
            
            # Wait for the thread to complete (with timeout)
            if not self.optimizer_thread.wait(1000):  # Wait for 1 second
                # Force termination if not finished
                self.optimizer_thread.terminate()
                self.optimizer_thread.wait()
            
            self.status_message.emit("Optimization stopped")
        else:
            self.status_message.emit("No optimization running")
    
    def on_optimization_progress(self, progress_data):
        """Handle progress updates from the optimization thread"""
        # Update the progress bar and other UI elements
        try:
            self.main_window.control_tabs.optimizer_widget.update_progress(progress_data)
            
            # Update status bar
            if 'progress' in progress_data and 'error' in progress_data:
                self.status_message.emit(
                    f"Optimization progress: {progress_data['progress']}%, Error: {progress_data['error']:.6e}"
                )

            # Check if real-time update data (control points) is available
            if 'control_y' in progress_data and self.main_window.current_airfoil in self.main_window.airfoils:
                # Make a temporary copy of the airfoil data for plotting
                # Avoid modifying the main self.main_window.airfoils dictionary during optimization
                temp_airfoil_data = self.main_window.airfoils[self.main_window.current_airfoil].copy()
                temp_airfoil_data['control_y'] = progress_data['control_y']
                
                # Create a temporary dictionary containing only the currently optimizing airfoil
                # Pass this to the plot widget to avoid plotting outdated data for other airfoils
                temp_airfoils_to_plot = {self.main_window.current_airfoil: temp_airfoil_data}
                temp_visibility = {self.main_window.current_airfoil: True} # Ensure it's visible
                
                # Update the plot with the temporary data
                self.main_window.plot_widget.update_plot(temp_airfoils_to_plot, temp_visibility, is_optimizing=True)

        except Exception as e:
            print(f"Error updating optimization progress: {e}")
    
    def on_optimization_complete(self, result_data):
        """Handle completion of optimization"""
        try:
            # Update the optimizer UI
            self.main_window.control_tabs.optimizer_widget.optimization_complete(result_data)
            
            # Check if this is a real-time update or final completion
            is_in_progress = result_data.get('in_progress', False)
            
            # Update the airfoil control points if available
            if 'control_y' in result_data:
                if self.main_window.current_airfoil in self.main_window.airfoils:
                    # Make a copy of the current airfoil data
                    airfoil_data = self.main_window.airfoils[self.main_window.current_airfoil].copy()
                    
                    # Update the y coordinates
                    airfoil_data['control_y'] = result_data['control_y']
                    
                    # Update the airfoil data
                    self.main_window.airfoils[self.main_window.current_airfoil] = airfoil_data
                    
                    # Update the plot
                    self.main_window.plot_widget.update_plot(
                        self.main_window.airfoils, 
                        self.main_window.airfoil_visibility
                    )
                    
                    # Only update control points display on final completion (not during real-time updates)
                    if not is_in_progress:
                        # Update control points display
                        self.main_window.update_control_points_display()
                        
                        # Emit signal to update any other UI elements
                        self.airfoil_updated.emit(self.main_window.current_airfoil, airfoil_data)
                        
                        # Show completion status
                        self.status_message.emit(
                            f"Optimization completed successfully. Final error: {result_data.get('final_error', 0):.6e}"
                        )
                else:
                    if not is_in_progress:
                        self.status_message.emit("Optimization completed but current airfoil no longer exists")
            elif not is_in_progress:
                # Report failure
                message = result_data.get('message', 'Unknown error')
                self.status_message.emit(f"Optimization failed: {message}")
        
        except Exception as e:
            self.status_message.emit(f"Error processing optimization results: {e}")
    
    def on_objective_function_changed(self, settings):
        """Handle changes to the objective function settings"""
        # Update the status message to reflect the changes
        obj_type = settings.get('type', 'unknown')
        self.status_message.emit(f"Objective function changed to: {obj_type}")
